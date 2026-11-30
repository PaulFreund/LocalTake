# Android-Audiogeräte: verfügbare Ein- und Ausgänge

Die ausdrückliche Geräteabfrage liest jetzt beide Rollen über
`AudioManager.getDevices`: Eingänge und verfügbare Ausgänge. Der gemeinsame
Java-Helfer `AudioInventory` öffnet keinen Stream, fordert keinen Fokus oder
Zugriff an und ändert keine Route. Die Abfrage bleibt eine bewusste UI-Aktion.
Beim Neustart ist die Liste leer; Quellen werden nicht automatisch freigegeben.

[Androids AudioManager-Vertrag](https://developer.android.com/reference/android/media/AudioManager)
beschreibt `GET_DEVICES_INPUTS` und `GET_DEVICES_OUTPUTS` als Bestand verbundener
Geräte. Daraus folgt keine aktive Wiedergaberoute. Jede Ausgangszeile nennt
deshalb Verfügbarkeit und unbestätigte Systemroute/Wiedergabeformate. Das
vorhandene explizite Raumaudio nutzt weiterhin die aktuelle Android-Systemausgabe.
Dieser erste Inventarlauf bestätigt noch keine Ausgangswahl oder akustische
Route. Der spätere Stand mit ausdrücklicher Ausgangswahl und Prüfung der
gemeldeten Route ist in [android-audio-routing.md](android-audio-routing.md)
separat beschrieben.

Interne Kennungen haben getrennte Rollenpräfixe und bleiben flüchtig. Gleiche
numerische IDs können in beiden Rollen vorkommen, ohne Quellen zu verwechseln.
Nur Eingänge kommen in die Mikrofonwahl. Nach Sortierung und Deduplizierung
werden Eingänge und Ausgänge jeweils separat nummeriert. Ungültige Kennungen,
falsche Rollen oder überschrittene Grenzen führen zu einer Fehlermeldung statt
zu einer angeblich leeren Liste oder einem Ersatzgerät. Pro Rolle höchstens
128 Einträge; Java begrenzt Namen auf 512 UTF-16-Einheiten unter Erhalt eines
Surrogatpaares an der Schnittkante, Rust auf 192 Anzeigezeichen und entfernt
Steuer-/Zeilentrennzeichen. Die anschließende
[Kameraübersicht](android-camera-inventory.md) ergänzt lesende Metadaten;
Kamerafreigabe und Aufnahme bleiben noch nicht angebunden.

## Prüfung vom 06.11.2026

176 reguläre Clienttests und die separat aktivierte endliche Sample-/Paketprobe
bestanden, insgesamt 177 frisch ausgeführte Tests. Drei neue Rustfälle prüfen
getrennte Rollen bei gleicher numerischer ID, unabhängige Nummern, Duplikate,
ungültige Ausgabe-IDs, Unicode und Grenzen. Drei portable Java-Prüfgruppen
prüfen die echte Produktionsmethode für Namensgrenzen ohne Android-Serviceaufruf.
Kein neuer Kern-/Server-/Web-Suitenlauf; der Kern blieb seit den früheren
334 Prüfungen unverändert. Format-/Diffprüfung der betroffenen Dateien bestanden.

Produkt-APK `ecb0b4d8`, 56.504.954 Bytes, gebaut, mit vorhandenem Debugschlüssel
signiert und regulär im eigenen API36-AVD aktualisiert. Alle neun ZIP-Einträge
auf CRC geprüft, ARM64-ELF, 16-KiB-Ausrichtung und Activity-Einstiege unabhängig
gelesen. 631 Compilerbelege: Stufe 0 außer SHA2 Stufe 3, Debug-/Overflowprüfungen
aktiv, Produkt-Profiler aus. Java/Dex und native Bibliothek verändert, vier
übrige Paketnutzdaten bytegleich zum Vorgänger `fb162f7e`.

AVD mit zwei CPUs/2 GiB, ARM64-Nativebridge, Hostaudio und Kameras aus:
Die tatsächliche Produkt-UI zeigt nach bewusstem Einlesen vier Eingänge,
zwei Ausgänge und null Kameras. Beide Ausgangszeilen und der Kamerahinweis
sind lesbar; aktive Route und Format werden nicht behauptet. Wiederholte
Abfrage bleibt gleich. Nach Leerlauf-Prozessneustart zunächst keine Abfrage;
erst erneuter Tastendruck liefert wieder denselben Bestand. Quellen bleiben
gesperrt und Mikrofonzugriff durchgehend abgelehnt. Screenshots wurden manuell
gelesen, keine OCR als Laufzeitbeweis verwendet.

Eine separate 12.691-Byte-Test-APK ruft exakt denselben Java-Helfer zweimal auf:
vier Eingänge und zwei Ausgänge, Arrays unverändert. Keine angeforderten Rechte,
keine nativen Medienpfade; Einstieg durch DUMP geschützt. Ihre einzige private
Quittung vor Deinstallation bytegleich gesichert. Gerätekennungen stehen nur in
lokalen Testbelegen, nicht in Tickettext oder Aufnahmemetadaten.

17 Räume, 671 Archivdateien, 52 Exportquellen, sieben Journal-/Zeigerdateien
und drei frühere öffentliche ZIPs bytegleich. Kein neuer Raum, Take, Writer
oder AAudio-Stream. Ablage aus, IME unverändert, keine Weiterleitung. Testpaket,
Produkt, AVD und eigener ADB beendet; relevante Prozesse/Ports leer. Die erste
12-Sekunden-Nachlaufprüfung lief ab, die spätere rein lesende Prüfung war leer;
kein Stop wiederholt und kein fremder Prozess beendet. Initiales SystemUI-ANR
über Wait beendet. Bereits vor dem Test ein SIGABRT des Bluetooth-Systemdiensts
beim Stackstart; der globale Crashpuffer bleibt danach bytegleich. Keine
Java-Fatal-Exception oder LocalTake-Crash darin. Daraus folgt keine Bluetooth-
Routingabnahme. Der frühe Splash-Frame ist kein gemessener Startzeitbeleg.

Der normale Windowsfensterlauf bleibt offen: Computer-Use scheiterte bereits
beim Kernel-Bootstrap mit einem fehlenden Pfad, vor Fensterwahl oder Eingabe.
Physische Geräte, API26–35, Hotplug während eines Streams, tatsächliches Routing,
Kamera, Apple und Edge-Wärme sind durch diesen Metadatenlauf nicht abgenommen.

Der Android-Produktbuilder verweigert jetzt vor SDK-/Buildaktionen weniger als
2 GiB freien Arbeitslaufwerkplatz; dieser Fehlerpfad wurde tatsächlich erreicht.
Eigene genau begrenzte Cache-/Builddateien wurden verlustfrei NTFS-komprimiert,
logische Größe und SHA erhalten. Keine Originale/Belege gelöscht oder verschoben.
528 eingefrorene Eingaben, Hash
`3a28642a1aefafe9ea1b30aaa7a230714e99c47f96bec27116a3c72ae94f48bb`.
Belege: `work/task155-android-device-list-verification.json` und
`work/android-device-list-runtime/`. Gesamtticket bleibt Todo.
