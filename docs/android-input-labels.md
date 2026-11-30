# Android-Eingänge unterscheiden

Android liefert für mehrere Audioeingänge teilweise denselben Produktnamen.
Die Geräteabfrage ergänzt deshalb den vom Betriebssystem gemeldeten Typ und
eine Nummer innerhalb der fertig sortierten Liste. Beides steht vor dem
Produktnamen und bleibt auf kleinen Bildschirmen sichtbar, wenn dessen Ende
gekürzt wird. Die interne Gerätekennung bleibt getrennt im Arbeitsspeicher.

`LocalTakeActivity.localTakeAudioInputs` übergibt Kennung, Typ und Produktname
an den Rust-Adapter. [AudioDeviceInfo.getType](https://developer.android.com/reference/android/media/AudioDeviceInfo)
ist seit API 23 verfügbar; der Build unterstützt weiterhin mindestens API 26.
Die Typwerte sind mit dem lokalen API-36-SDK abgeglichen. Unbekannte neuere
Typen erscheinen neutral als „Unbekannter Eingang“, behalten aber ihre echte
interne Zuordnung. Eine ungültige Kennung wird verworfen, ohne Ersatzgerät.

Der schmale Parser in `apps/native/src/android_inputs.rs` begrenzt den
Produktnamen auf 192 Zeichen, entfernt Steuer-/Zeilentrennzeichen und behält
die bisherigen 128-Eingänge-/256-Anzeigezeichen-Grenzen. Duplikate werden
anhand der internen Kennung entfernt. Erst nach der Sortierung werden die
Nummern 1 bis 128 vorangestellt; sie sind keine dauerhafte Geräteidentität.
Ein erneutes Einlesen erzeugt eine neue Liste und hebt die vorherige
Quellenfreigabe wie bisher auf. Beide Auswahllisten verwenden dieselbe
Reihenfolge und dieselben internen Kennungen.

Hinzufügen, Ersetzen und Sperren bleiben ausdrücklich. Berechtigung,
Geräteabfrage und Quellenwahl öffnen allein keinen Eingang. Die Wahl für
die nächste Vorbereitung ersetzt keine Quelle einer laufenden Aufnahme.
Aufnahme-Metadaten verwenden weiterhin logische Namen wie „Mikrofon 1“;
Gerätekennung, Typbezeichnung und Listennummer werden nicht als
Aufnahmeidentität gespeichert. Geräteformate sind weiterhin bis zur echten
Vorbereitung unbestätigt.

## Prüfung vom 06.11.2026

Vier neue Prüfungen und alle 160 Clienttests bestanden: identische Namen,
Sortierung/Deduplizierung mit exakter Kennungszuordnung, begrenzte lange
Unicode-Namen, unbekannte Typen/ungültige Beschreibungen sowie ausdrücklicher
Ersatz ohne Übernahme der Anzeigebezeichnung in die Aufnahme-Metadaten.
Kein nativer Eingang wird dafür geöffnet.

APK `ffd4b4c2` mit vorhandener Debugsignatur gebaut, unabhängig auf
ZIP/ARM64-ELF/16-KiB/Bibliotheken/Activity-Einstiege geprüft und regulär im
eigenen API-36-AVD aktualisiert. Java/Dex und Rust-Adapter gemeinsam erneuert;
vier übrige Paketbestandteile bytegleich zum vorherigen APK `1b89e490`.
631 Cargo-Artefakte bestätigen weiterhin SHA2 Stufe 3, übrige Pakete Stufe 0,
aktive Debug-/Overflowprüfungen und fehlenden Produkt-Profiler.

Im tatsächlichen AVD erscheinen bei identischem Produktnamen:

1. FM-Tuner
2. Internes Mikrofon
3. Remote-Mix
4. Telefonie

Alle Typen und Nummern sind in Hinzufügen- und Ersatzliste lesbar. Vor
Android-Freigabe ist Hinzufügen gesperrt. Nach ausdrücklichem Hinzufügen von
Eintrag 2 zeigt der Bestand genau diese eine Quelle. Die Auswahl von Eintrag 4
als Ersatz verändert den Bestand erst nach ausdrücklicher Bestätigung;
danach bleibt genau eine Quelle, nun Telefonie. Erneutes Einlesen zeigt
dieselben vier Bezeichnungen und sperrt wieder sämtliche Quellen. Diese
Beobachtungen stammen aus manuell geprüften SDK-Screenshots, nicht aus OCR.

Nach Ersatz und Refresh separat geprüft: keine AAudio-Öffnung, kein Writerstart,
keine interne Eingangskennung im Produktlog, keine neue Raum-/Archivdatei.
Neun Räume und 671 Archivdateien einschließlich des unbestätigten alten Rests
bleiben bytegleich. Kein Raum, Koordinator, Take, Liveversand oder echter
Sensor geöffnet. Quellen gesperrt, Ablage durchgehend aus; Mikrofonrecht und
Testflags zurückgesetzt, IMEs durchgehend unverändert. Keine Test-IME oder
Weiterleitung eingerichtet. Produkt/Emulator/ADB samt SDK-Helfern beendet;
fremde Prozesse unberührt. Der bekannte Boot-SystemUI-Hänger wurde über Wait
vor der eigentlichen Prüfung beendet. Ein früher Add-Tap traf nach Reflow den
Feldrand; die tatsächliche Freigabe wurde anschließend separat bestätigt.

Belege: `work/task155-android-input-labels-build-proof.json`,
`work/android-input-labels-runtime/cleanup.json`,
`work/task155-android-input-labels-verification.json`.
Die tatsächliche AAudio-Routennutzung wurde in dieser Runde nicht neu durch
eine Aufnahme geprüft; die Identitätszuordnung ist durch die Modelltests
abgedeckt. Frühere WAV-/Queue-Messungen bleiben unverändert. Keine neuen
Web-/Kern-/Server- oder normalen Windowsfensterläufe als frisch ausgegeben.
Physische Geräte, API 26–35, reale Thermik und Apple-Abnahmen bleiben offen.
Als Nächstes den tatsächlichen Android-Liveaudio-/Opus-Versand zu einem
isolierten Webpeer und das geordnete Beenden prüfen.
