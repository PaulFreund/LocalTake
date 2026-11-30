# Echten Windows-Aufnahmeordner prüfen

Der Test verwendet den normalen Produktionsclient, seine Geräteprüfung und
Bedienelemente. Edge erhält ausschließlich seine eigenen Testkamera- und
Testmikrofonsignale; der Ton bleibt stumm. Es werden keine echten Sensoren
geöffnet. Voraussetzung sind ein vorhandener dokumentierter Produktionsbuild
samt Offline-Cache und ein dokumentierter lokaler Rust-Koordinatorbuild.
Konfiguration, Quellen, Testtreiber und ausführbare Dateien werden vor dem Start
anhand ihrer gesicherten Größen und SHA-256 geprüft. Der Test baut und installiert
nichts und greift auf keinen Produktivserver zu.

## Vorbereiten und starten

Im vorhandenen Checkout auf ENVY, `C:\prj\LocalTake`. Beispiel mit den bereits
geprüften lokalen Builds 330 und 332:

```powershell
$taskFolderConfig = 'work/native-folder-config-' + [guid]::NewGuid().ToString('N') + '.json'
node scripts/native-folder-smoke.mjs --prepare work/task155-turn330-build-result.json work/task155-turn332-server-build-a2-result.json $taskFolderConfig native
node scripts/native-folder-smoke.mjs --check $taskFolderConfig
node scripts/recovery-smoke.mjs native-folder $taskFolderConfig
```

`--prepare` schreibt ausschließlich eine neue Konfiguration; `--check` prüft sie.
Beide starten weder Browser noch Koordinator. Der letzte Befehl erzeugt einen
frischen Ausgabeordner und ein eigenes Edge-Profil unter `work`, einen leeren
kurzen Testordner `C:\LT155-…` mit Erkennungsdatei sowie einen eigenen
Loopback-Koordinator. Ein vorhandener Ausgabeordner oder geänderte Pins werden
abgewiesen. Bestehende Testbelege werden nicht überschrieben. Nach einem
gestarteten Versuch eine neue Konfiguration erzeugen.

## Erforderliche Bedienung

Im Edge-Fenster **LocalTake native folder test (native)** den Knopf
**Ordner wählen** anklicken. Im echten Windows-Dialog genau den im Testprotokoll
genannten neuen `C:\LT155-…`-Ordner auswählen und dessen Schreibzugriff erlauben.
Keinen vorhandenen Aufnahmeordner auswählen. Der Test prüft Namen und Inhalt
seiner Erkennungsdatei, bevor er die eigentliche Aufnahme startet.

Nach Reload oder regulärem Browserneustart kann Edge erneut Zugriff verlangen.
Dann im selben markierten Fenster **Freigeben** anklicken und denselben
Testordner erlauben. Falls die Freigabe erhalten bleibt, wird kein zusätzlicher
Dialog erzwungen; das Ergebnis benennt, welche Wiederfreigaben tatsächlich
angefordert wurden. Je Bedienphase gilt eine Frist von 180 Sekunden. Danach
beendet der Test seine eigenen Browser-/Koordinatorprozesse und behält den
Fehlerbeleg. Keine automatischen Änderungen an Browser- oder Windows-Rechten.

## Automatischer Ablauf und Ergebnis

Der normale Gerätecheck muss bestehen. Dann folgen eine lokale Einzelaufnahme
mit mindestens zwei live bestätigten Segmenten je Quelle, normaler Stopp,
Hash-/Identitätsprüfung, Reload und Prüfung der unveränderten Originale.
Die normale Oberfläche exportiert die Sitzung. Beide ursprünglichen
Browser-/Koordinator-Lebenszeiten werden beobachtet; der Browser wird regulär
geschlossen und mit demselben Festplattenprofil geöffnet. Der wiedergefundene
Bestand muss dieselben Identitäten und ein vollständiges verifiziertes Archiv
zeigen. Nach Reload/Neustart wird die alte Aufnahme über **Frühere Sitzungen**
geöffnet. Ein erneuter Export erhält Medienbytes und Änderungszeiten.

Im nativen Modus bleibt `showDirectoryPicker` unverändert. Zusätzlich zu den
Browserbelegen werden die Dateien direkt über Node/Windows gelesen; relative
Pfade dürfen den eigenen Testordner nicht verlassen, Symlinks/Junctions werden
abgewiesen. Geprüft werden Segmentlängen und SHA-256, Originalidentitäten,
Archivmedien und ihre Chunkhashes sowie kopierte Metadaten. Normale bestätigte
Bereinigung vollständiger Rohdaten ist zulässig; das Archiv wird dagegen
nachgeprüft. Worker, Audio-Worklets und Aufnahme-/Originalsperren müssen frei sein.

`result.json` und kleine JSON-/Logbelege stehen im angegebenen Ausgabeordner.
Testprofil, synthetische Originale und Exporte bleiben lokal erhalten. Der Test
löscht keine fremden Prozesse oder vorhandenen Aufnahmen. Keine Dateien werden
angehängt oder hochgeladen.

## Vorbereitung ohne Windows-Dialog

Mit dem ausdrücklichen Modus `opfs-rehearsal` kann derselbe Ablauf ohne Bedienung
vorbereitet werden. Nur in diesem Modus ersetzt ein OPFS-Handle das Ergebnis der
Ordnerwahl. Das Ergebnis meldet ausdrücklich `nativeAcceptance: false`.
Dieser Vorbereitungslauf beweist weder den Windows-Picker noch dessen
Wiederfreigabe oder einen nativen Dateianbieter. Der native Fall wird dadurch
nicht als bestanden gezählt.

Auch der echte Einzelordnerlauf nimmt keine koordinierte Mehrteilnehmersitzung,
keinen Rechteentzug während eines Schreibens, vollen/langsamen Datenträger,
Cloud-Dateianbieter, realen Sensor, Handy-Lifecycle oder Wärmeverbrauch ab.
Diese Grenzen bleiben in der [Wiederaufnahmematrix](recovery-matrix.md) und im
[Anforderungsabgleich](acceptance.md) getrennt offen.
