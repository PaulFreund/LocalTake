# Android-Ausgang wählen und gemeldete Route prüfen

Vor dem Raumöffnen lässt sich die Android-Systemausgabe oder ein Ausgang aus
der ausdrücklich gelesenen Geräteliste wählen. Die Wahl bleibt im Prozess;
Gerätekennung und Bezeichnung werden nicht im Raum, Profil oder Aufnahmebestand
gespeichert. Erneutes Einlesen setzt die Wahl auf Systemausgabe zurück. Ein
App-Neustart beginnt ebenfalls mit Systemausgabe und ohne gelesenen Bestand.
Jeder Raum beginnt stumm; erst „Raumaudio hören“ öffnet die Ausgabe.

Ein Raum bindet die Wahl bis zum tatsächlichen Close/Join seines Ausgabeworkers,
auch während Mute oder nach abgebrochenem Warten auf das Beenden. Erst danach
kann ein anderer Ausgang für den nächsten Raum gewählt werden. Aufnahmequellen,
Mikrofonrecht, Liveversand und Originalqualität sind davon unabhängig.

Der AAudio-Builder erhält bei ausdrücklicher Gerätewahl die aktuelle interne
Ausgangskennung. Anschließend vergleicht der Adapter die tatsächlich gemeldete
Route. Android kann einen anderen Ausgang als den angeforderten liefern; diese
Möglichkeit ist im offiziellen
[AAudio-Vertrag](https://developer.android.com/ndk/reference/group/audio)
beschrieben. Ein Ersatzgerät wird deshalb abgewiesen. Systemwahl bindet den
anfangs tatsächlich gemeldeten Ausgang, ohne ihn dauerhaft zur Geräteidentität
zu machen. Die Formatprüfung bleibt 48 kHz, Float, Stereo, shared mode und
innerhalb des bisherigen Pufferbudgets.

Ab API36 wird `AAudioStream_getDeviceIds` optional aufgelöst und die vollständige
gemeldete Liste geprüft. Mehrere, fehlende oder ungültige IDs sind kein Beleg für
genau einen gewählten Ausgang und werden abgewiesen. Fehlt die Funktion auf
API36, bleibt die Ausgabe stumm. Auf API26–35 steht nur die gemeldete primäre ID
über `AAudioStream_getDeviceId` zur Verfügung; zusätzliche gleichzeitige Routen
sind dort nicht bestätigt. Der API36-Einstieg wird nicht stark importiert;
die bisherige API26-Ladegrenze bleibt erhalten.

Prüfungen vor/nach dem Start, pro Ausgabequantum und vor jeder begrenzten
Teilschreibung erkennen Änderungen der gemeldeten Route. Fehler deaktivieren
nur die aktuelle Playback-Revision; Worker/Stream werden tatsächlich geschlossen,
und ein erneuter Versuch verlangt bewusstes Einschalten. Die Prüfung ist keine
atomare Sperre gegen OS-Routing zwischen zwei Aufrufen. Bereits an Android
übergebene oder gepufferte Samples lassen sich nicht zurückholen. Eine
akustische Prüfung und echtes Bluetooth-/USB-Hotplug bleiben separate Nachweise.

## Automatische und Paketprüfung vom 06.11.2026

179 reguläre Clienttests und die separat aktivierte endliche Sample-/Paketprobe
bestanden, insgesamt180. Drei neue Fälle prüfen Rollen-/ID-Grenzen, fehlenden
Geräteersatz und gebundene Systemroute sowie die flüchtige Wahl über Mute und
Raumbeendigung. Die vorhandene Prüfung eines gehaltenen tatsächlichen Output-
Drops bestätigt zusätzlich, dass die Wahl bei abgebrochenem Close-Warten
gesperrt bleibt. Unveränderter Kern seit den früheren334 Prüfungen; keine neue
Kern-/Server-/Web- oder Java-Unitsuite.

APK `65dc311d`,56.676.986Bytes, mit vorhandenem Schlüssel gebaut/signiert.
Neun ZIP-CRCs, ARM64-ELF,16-KiB-Ausrichtung und Activity-Einstiege unabhängig
geprüft. Alle fünf übrigen Paketnutzdaten einschließlich Java/Dex bytegleich
zum Vorgänger.631 Compilerbelege behalten opt0 außer SHA2 opt3, Debug-/Overflow-
prüfungen aktiv und Produkt-Profiler aus. Alle30 starken AAudio-Imports entsprechen
dem früheren API26-Headerabgleich; der neue API36-Name steht nur für dynamisches
Auflösen im Paket. Daraus folgt keine Abnahme auf einem API26-Gerät.

Nach dem ersten Produktbuild bekam der Emulatorhelfer zusätzlich eine Startprüfung
vor der ersten ADB-Abfrage. Der beobachtete frühere Platzfehler hatte zwar
keinen Emulator gestartet, aber bereits den eigenen ADB-Daemon; dieser wurde
generationsgeprüft normal beendet. Die zweite Prüfung unmittelbar vor dem
Emulatorstart bleibt erhalten, Status/Stop sind von der Startgrenze ausgenommen.
Der erste APK-Baustand und seine exakten später geänderten Quellen sind separat
erhalten; der abschließende Build verwendet den finalen Quellenstand.

## Tatsächlicher API36-AVD-Lauf

Eigener AVD, zwei CPUs/2 GiB, ARM64-Nativebridge; Hostaudio/Kameras aus. Eigener
Loopback-Koordinator ohne Browser, Medienpeer oder externe ICE-Dienste. Ein
Raum erstellt und danach immer derselbe gespeicherte Zugang bewusst geöffnet.
Die markierte Wahl ändert den gebundenen Ausgang erst nach Bestätigung.
Wahl/Bestand öffnen keinen Stream. Die UI sperrt die Wahl auch bei stummem
Fehlerzustand eines noch offenen Raums.

| Produkt-APK | Aktion | angenommene Stille-Frames ohne Priming | Unterläufe |
| --- | --- | ---: | ---: |
| 65dc311d | gewählter Lautsprecher, dann Mute | 2.400.000 | 0 |
| 65dc311d | gewählter Lautsprecher, dann Home | 605.760 | 0 |
| 79c5cde4 | Systemausgabe nach bewusstem Reset, dann Mute | 1.895.040 | 0 |

Alle drei Streams bestätigen 48kHz/Float/Stereo/shared und die vollständige
API36-Routenliste. Tatsächlicher Puffer2180Frames, Quantum960, Priming jeweils
960Frames. Insgesamt4.900.800 angenommene Medienframes, alle null; dies bestätigt
API-Verarbeitung, keine akustische Wiedergabe. Stop/Close jeweils0, Fokus danach
tatsächlich freigegeben. Keine allgemeine Latenz-/Leistungsfolgerung aus diesen
Zahlen. Home schließt den Raum; Rückkehr öffnet keinen Stream automatisch.

Der zusätzlich angebotene Telefonie-Ausgang wird in beiden APKs bereits beim
AAudio-Öffnen mit -896/AAUDIO_ERROR_INTERNAL abgewiesen. Kein nutzbarer Stream,
kein Ersatz über Lautsprecher, Fokus wieder freigegeben. Damit wurde ein echter
Öffnungsfehler geprüft; die Abweisung einer vom Treiber ersetzten Route und
Routenwechsel während I/O sind hier durch die Modelltests, nicht durch einen
erzwungenen physischen Wechsel belegt. Final APK79c5cde4 enthält zusätzlich nur
den präziseren Hinweis „Gewählten Ausgang prüfen“ statt des bisherigen
Standardausgabe-Hinweises. Beide Pakete haben56.676.986Bytes.

Nach Home ist die Wahl wieder möglich. Bewusste Geräteabfrage setzt Hint und
Auswahlliste auf Systemausgabe zurück; kein automatisches Hören. Der neue
Prozess nach regulärer Aktualisierung beginnt ebenfalls mit Systemausgabe und
ohne Inventarabfrage. Die Prüfung ist als Aktualisierung mit Prozessneustart
geführt, keine zusätzliche ungemessene reine Neustartserie behauptet.

17 alte Räume/671 Archive,52 Exportquellen,7 Journal-/Zeigerdateien und3 frühere
öffentliche ZIPs bytegleich, jetzt18 Räume. Kein neuer Take, Capture oder Writer,
Quellen gesperrt, Mikrofon durchgehend abgelehnt. Test-IME enthält keine privaten
Dateien; vor Entfernen leerer Bestand festgestellt. IME wiederhergestellt,
Weiterleitung entfernt, Produkt/Koordinator/AVD/eigener ADB beendet. Erste12s-
Nachlaufprüfung abgelaufen, spätere rein lesende Prozess-/Portprüfung leer;
kein Stop wiederholt oder fremder Prozess beendet.

Boot zeigte Process-system-/System-UI-ANRs, jeweils Wait. Ein Bluetooth-
Systemdienst-SIGABRT bereits vor den Tests; globaler Crashpuffer danach bytegleich,
keine Java-Fatal-Exception/kein LocalTake-Crash. Ein Screenshot der noch leeren
Bestandsansicht zeigt überlappende Bereiche am Übergang zur Originalablage;
vollständige Handy-Layoutabnahme bleibt offen. Physische Geräte, echtes Hotplug,
API26–35 und zusätzliche Routen dort, Kamera, Apple/Windowsfenster und Edge-Wärme
bleiben separate Nachweise.

Die dort beobachtete Überlappung des Gerätebereichs wurde anschließend bei
360/480 logischen Pixeln mit leerem und gefülltem Inventar behoben und geprüft;
siehe [Gerätelayout](native-device-layout.md). Das ersetzt keine vollständige
Handy-Layoutabnahme.

52 genau begrenzte eigene Cache-/Builddateipfade verlustfrei komprimiert,
logische Größe/SHA erhalten; keine Originale/Belege gelöscht oder verschoben.
529 finale Eingaben, Hash
`6657a2a59b2e48af36ed52969b4338c9a1ca6b3afa89ed0f6aa4aaa20abe3e74`.
Belege `work/task155-android-route-verification.json` und
`work/android-route-runtime/`. Gesamtticket bleibt Todo; Kamera-/Geräteparität
und frühere Medien-/Speicherdefekte weiterführen.
