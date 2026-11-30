# Gerätebereich auf kleinen Bildschirmen

Am 06.11.2026 im eigenen API36-AVD geprüft. Der Gerätebereich der gemeinsamen
Slint-Oberfläche reserviert nun die tatsächliche Höhe seiner umgebrochenen
Absätze. `DeviceParagraph` verwendet `min-height: self.preferred-height` und
keine zusätzliche vertikale Streckung. Das gilt auch für bedingte Bereiche und
Inventarzeilen. Texte, Schaltflächen, Callback-Bindungen und Freigaben bleiben
inhaltlich gleich; nur `apps/native/ui/studio.slint` wurde im Produkt geändert.

Die alte Ansicht ohne Inventarabfrage ließ die folgende Gruppe
„Originalablage und Übertragung“ über den Quellenstatus und die Sperrschaltfläche
malen. Die Mindesthöhe macht die benötigte Höhe zur Layoutbedingung. Slints
[Textreferenz](https://docs.slint.dev/latest/docs/slint/reference/elements/text/)
und [Layoutreferenz](https://docs.slint.dev/latest/docs/slint/guide/language/coding/positioning-and-layouts/)
beschreiben Größenbedingungen; ein
[Bericht im Slint-Projekt](https://github.com/slint-ui/slint/issues/12776)
beschreibt eine ähnliche fehlende Höhenfortpflanzung bei umgebrochenem Text.
Die lokale Diagnose folgt aus dem reproduzierten Fehler und dem Vergleich nach
der Korrektur; sie behauptet keine vollständige Diagnose des Compilers.
Slint bleibt auf 1.18.1 fixiert, ohne Abhängigkeits- oder Profiländerung.

## Tatsächlicher Vergleich

Dasselbe isolierte Android-16-Gerät, ARM64-Nativebridge, zwei CPUs/2 GiB,
Hostaudio und Kameras aus. Physische Anzeige 720×1280 bei 320 dpi, Fontskalierung
1.0; damit 360×640 logische Pixel vor den Systemleisten. Die bisherige APK
`79c5cde4` reproduziert die Überlappung in
`android-layout-before-empty-overlap.png`.

Die regulär aktualisierte APK
`d95a3a80db059bd7a5cd60db40211d567c8508cf30bb7859107536c51dc45bec`
hat 56.717.946 Bytes. Neun ZIP-CRCs, ARM64-ELF, 16-KiB-Ausrichtung und
Activity-Einstiege unabhängig geprüft. Fünf andere Paketnutzdaten einschließlich
Dex sind bytegleich zur vorherigen APK. 631 Compilerbelege behalten opt0 außer
SHA2 opt3, Debug-/Overflowprüfungen und ausgeschalteten Produkt-Profiler.

| Breite | Ohne Inventarabfrage | Nach bewusster Abfrage |
| --- | --- | --- |
| 360 logische Pixel | Quellenstatus und Sperrschaltfläche vor der nächsten Gruppe, keine Überlappung | Vier Eingangs-/zwei Ausgangszeilen und Kamerahinweis getrennt lesbar, nächste Gruppe darunter |
| 480 logische Pixel | Nach bewusstem Leerlauf-Prozessneustart ohne Inventar dieselbe Trennung | Nach erneuter Abfrage derselbe Bestand und getrennte Folgegruppe |

Die zweite Breite verwendet nur im eigenen AVD eine temporäre Anzeigegröße
960×1280 bei unveränderter Dichte. Die ursprüngliche Größe wurde wiederhergestellt.
Referenzbilder sind `android-layout-after-empty-transition.png`,
`android-layout-after-filled-transition.png`,
`android-layout-wide-empty-transition.png` und
`android-layout-wide-filled-boundary.png` im bestehenden Geräteverzeichnis.
Die Sichtprüfung verwendet die tatsächliche Oberfläche, keine nachgebaute
Testansicht und kein OCR-Ergebnis. Alle Quellen bleiben gesperrt, Mikrofonzugriff
abgelehnt. Es wurden keine Aufnahme-, Wiedergabe-, Ordner- oder Exportaktionen
ausgelöst und kein Raum geöffnet.

18 Räume, 671 Archivdateien, 52 Exportquellen, sieben Journal-/Zeigerdateien
und drei öffentliche ZIPs sind vor/nach dem Lauf bytegleich. IME und Weiterleitung
unverändert, Ablage aus. Kein neuer Raum oder Take. Produkt und eigener SDK-Lauf
normal beendet; generationsgeprüfter ADB-Stop, Prozess-/Portprüfung leer, kein
fremder Prozess beendet. Keine Komprimierung, Löschung oder Verschiebung nötig.

Beim Boot erschien ein SystemUI-ANR, mit „Wait“ bestätigt. Globaler Crashpuffer
vor/nach den Produktprüfungen leer. 21 gespeicherte Produktlogs enthalten keinen
Capture-/Writer-/AAudio-Open-, Fatal- oder Binding-Loop-Beleg. Der erste
Shell-Leseversuch für öffentliche ZIPs wurde abgewiesen; der direkte ADB-Lesepfad
lieferte danach die vollständigen Bytes mit passender Größe und SHA.

Keine neue Rust-/Kern-/Server-/Web-/Java-Unitsuite für diese reine Layoutänderung;
die früheren 180 Client- und 334 Kerntests werden nicht als frisch ausgeführt
gezählt. Frisch sind Android-Kompilierung, Paketprüfungen und die vier UI-Fälle.
529 Produkteingaben, Hash
`fff9da45d559da50875d537f2650d4ab06fd34f675bab18bab60842ae530f668`.
Belege: `work/task155-android-layout-verification.json` und
`work/android-layout-runtime/`.

Andere Ansichten, ausgewählte Kamera-/Mikrofonquellen und Fehlertexte, zusätzliche
Fontskalierungen, physische Geräte und die normale Windowsfenster-Abnahme sind
damit nicht vollständig geprüft. Kamera-/Quellenparität, bekannte Medien-/
Speicherdefekte und Apple-/Edge-Wärmeabnahmen bleiben weitere Arbeit.
