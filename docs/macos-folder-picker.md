# macOS: native Ordnerwahl

Stand 08.11.2026 / TASK-0155 turn192. Der normale `FolderPicker` besitzt jetzt
einen AppKit-Quelladapter für Originalablage und Exportziel. Der bestehende
Windows-Adapter bleibt angebunden. Acht neue synthetische Prüfungen des
gemeinsamen Dialogschutzes sowie der Mac-Pfad-/Ergebnis-/Sandbox-Regeln und
15 bestehende Geräteprüfungen bestanden auf ENVY. Normaler Windows-Client und
Geräte-Probetreiber bauen mit dem fixierten Lockfile. Ein Mac-Build, der
SDK-Abgleich und ein tatsächlicher Dialoglauf stehen weiter aus.

## Dialog und Besitz

Der Mac-Adapter verlangt `MainThreadMarker`, einen verfügbaren Slint-Fensterhandle
und dessen echtes AppKit-`NSWindow`. Beides bleibt während der synchronen
Ordnerwahl erhalten. Ein `NSOpenPanel` läuft als app-modaler Dialog mit eigener
nativer Ereignisschleife. Es ist kein asynchrones Sheet und kein eigener
Dialogthread. Nur ein vorhandener Ordner ist wählbar; Dateien, Mehrfachauswahl,
Ordnererstellung im Dialog und das Öffnen von Dateipaketen als Ordner sind aus.
Ein ungültiger oder verschwundener bisheriger Pfad wird nicht neu erstellt und
nicht als bestätigte Auswahl übernommen.
[Apple: NSOpenPanel](https://developer.apple.com/documentation/appkit/nsopenpanel),
[Apple: runModal](<https://developer.apple.com/documentation/appkit/nssavepanel/runmodal()>),
[Slint: nativer Fensterhandle](https://docs.slint.dev/latest/docs/rust/slint/struct.Window#method.window_handle).

Der gemeinsame Schutz lässt auch während verschachtelter Modal-Callbacks nur
einen Auswahlaufruf zu. Er hält den Aufruf bis zur tatsächlichen Rückkehr offen,
auch bei Fehler oder Abbruch; ein RAII-Guard setzt den Zustand zurück. Beim
Schließen wird zuerst die Schließsperre gesetzt und dann der tatsächlich
besessene Dialog abgebrochen. Auf macOS ist das Panel über `Retained` besessen;
der `RefCell`-Borrow endet vor dem nativen `cancel`-Aufruf. Der Besitzer wird auch
bei Rust-Unwind entfernt. Nach Shutdown werden späte Auswahlwerte und Fehler
unterdrückt. Ein weiterer Aufruf öffnet kein neues Panel.

Die vorhandenen UI-Callbacks ändern die Originalablage erst über den bestehenden
Raum-/Dateiauftrag; Exportauswahl setzt nur das Ziel in der Oberfläche. Abbrechen
ergibt keine Auswahl. Die vorherigen Pfade bleiben bei Abbruch/Fehler erhalten.
Dialog-/Dateisystemaufrufe sind synchron und haben keine harte Abschlussfrist.
Der Mac-Aufruf und der reale Abbruch während App-Ende sind noch nicht geprüft.

## Pfad und Sandbox

Nur genau eine File-URL mit erfolgreicher Dateisystemkonvertierung wird
akzeptiert. Der Pfadpuffer umfasst höchstens 32768 Bytes, muss nullterminiert
sein und einen absoluten UTF-8-Pfad mit höchstens 4096 UTF-16-Einheiten enthalten.
Der tatsächliche Mac-Adapter prüft zusätzlich, ob der gewählte Ordner noch
existiert. Nicht darstellbare Dateinamen werden mit einem Hinweis abgewiesen;
es gibt keine verlustbehaftete Umdeutung auf einen anderen Pfad. Das ist nötig,
weil Profil und Exportoberfläche derzeit UTF-8-Zeichenketten speichern.

Ein gespeicherter Pfad ersetzt kein dauerhaftes Sandbox-Recht. Vor der
Panelerzeugung liest der Adapter deshalb ausschließlich das eigene
`com.apple.security.app-sandbox`-Entitlement. Fehlt es ohne Lesefehler oder ist
es ausdrücklich `false`, gilt der derzeitige direkte Desktoppfad. Bei `true`,
Lesefehler oder unerwartetem Datentyp wird die Ordnerwahl mit einem Hinweis
abgewiesen. Kein Umweg über Umgebungsvariablen und keine Änderung der Sandbox,
Signierung oder Systemfreigaben. Dauerhafte Security-Scoped Bookmarks und
Wiedererteilung für ein sandboxiertes App-Bundle bleiben eine eigene offene
Implementierung. Dieser Schritt implementiert keine Store-Paketierung.
[Apple: Sandbox-Dateizugriff](https://developer.apple.com/documentation/security/accessing-files-from-the-macos-app-sandbox),
[Entitlement-Abfrage](<https://developer.apple.com/documentation/security/sectaskcopyvalueforentitlement(_:_:_:)>),
[eigener SecTask](<https://developer.apple.com/documentation/security/sectaskcreatefromself(_:)>).

Task, zurückgegebener Entitlementwert und etwaiges Fehlerobjekt werden jeweils
als übergebene CF-Referenz übernommen und freigegeben. Fehlertexte geben keine
Signierungsidentitäten, Pfade oder CF-Debugbeschreibungen aus. Die ursprünglichen
Apple-API-Verträge und die exakten lokalen Bindingquellen wurden gelesen;
dieser Quellenabgleich ersetzt keinen Apple-Compiler- oder Laufzeitnachweis.

## Abhängigkeiten und Prüfung

Vier direkte Mac-Abhängigkeiten verweisen auf bereits vorhandene Versionen:
`objc2=0.6.5`, AppKit/Foundation/CoreFoundation jeweils `0.3.2`. Der gemeinsame
Raw-Window-Handle ist `0.6.2`. Manifest und Lockfile wurden entsprechend ergänzt;
nach Entfernen genau dieser vier neuen Root-Verweise stimmen die vorherigen
Lockfile-Bytes vollständig. Alle 721 Paketidentitäten, Versionen und Prüfsummen
bleiben erhalten, kein Paket oder Versionsupdate kam hinzu. Die verwendeten
Bindings sind unter MIT beziehungsweise Zlib/Apache-2.0/MIT verfügbar; vorhandene
Slint-Lizenz-/About-Hinweise bleiben unverändert.
[objc2](https://docs.rs/crate/objc2/0.6.5),
[AppKit](https://docs.rs/crate/objc2-app-kit/0.3.2),
[Foundation](https://docs.rs/crate/objc2-foundation/0.3.2),
[CoreFoundation](https://docs.rs/crate/objc2-core-foundation/0.3.2).

Gezielt auf einem eingerichteten Windows-Builder:

```powershell
cargo test -p localtake-native --bin localtake-native --offline --locked folder_picker:: -- --test-threads=2
cargo test -p localtake-native --bin localtake-native --offline --locked devices:: -- --test-threads=2
cargo build -p localtake-native --bin localtake-native --example device_probe --offline --locked
```

Die acht neuen Tests prüfen verschachtelte Aufrufe, Abbruch/Fehler, späte
Ergebnisse nach Shutdown, Wiederöffnungssperre und Rust-Unwind sowie die
Konvertierungs-/Rückgabe-/Sandbox-Regeln. Dabei wird kein echter Windows- oder
Mac-Dialog geöffnet. Die Geräteprüfungen bleiben ebenfalls synthetisch.
Unter Windows wird der AppKit-/Security-Adapter durch Cfg ausgeschlossen;
kompiliert werden der gemeinsame Dialogschutz und die Entscheidungsfunktionen.

Auf einem bereitgestellten Mac:

```sh
sh scripts/native-macos-devices-check.sh
# Mit vorhandenem Cargo-Cache:
sh scripts/native-macos-devices-check.sh --offline
```

Der ergänzte Prüfweg prüft nun auch die Objective-C-Selectoren, Modalwerte und
SecTask-C-Signaturen gegen die tatsächlichen SDK-Header (`-fsyntax-only`), führt
beide synthetischen Testfilter aus und baut Client/Probetreiber. Er startet kein
Panel, keine Sensoren/Ausgabe, keine Signierung und keine Veröffentlichung.
Anschließend fehlen weiterhin echte Auswahl-/Abbruch-/Schließ-/Dateirechte- und
Neustarttests. Für den vorhandenen Mac-Zugang ist Frage264 offen; Frage261
betrifft den getrennten Windows-Webordner-/Pixel-Nachweis.
