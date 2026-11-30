# Android-Kameraberechtigung

Der Gerätebereich hat einen eigenen Knopf für die Android-Kameraberechtigung.
Start, Rückkehr zur Activity und Geräteabfrage fordern sie nicht automatisch an.
Ablehnung lässt die übrige Anwendung verfügbar; ein weiterer Versuch braucht
einen erneuten Tastendruck. Mikrofon und Kamera können über denselben Activity-
Besitzer höchstens einen Berechtigungsdialog gleichzeitig anfordern.

Das Manifest deklariert `CAMERA`; Kamera und Autofokus sind optionale Merkmale.
Eine Systemfreigabe wählt keine Quelle und öffnet keine Kamera. Seit357 gibt es
ab API33 einen getrennten ausdrücklichen Auswahl-/Ersatzfluss über die aktuelle
[Kameraübersicht](android-camera-inventory.md). Er bindet eine flüchtige Wahl
genau an einen Raum und den bestehenden Camera2-Live-/Originalpfad. Die
generische `android_cameras::CAPTURE_SUPPORTED`-Factory bleibt gesperrt.
Ein negativer aktueller Berechtigungsstatus entwertet bestehende Freigaben und
stoppt auch vorbereitete Quellen; ein späterer positiver Status belebt sie nicht
wieder. Listenwahl und Raumfreigabe allein öffnen keine Kamera. Build- und
portable Nachweise357 stehen in `work/task155-turn357-checkpoint.json`;
physische Medien-/Berechtigungsabnahme bleibt offen.

`CameraPermission` verwaltet nur Anfragezustände. Jede Statusabfrage liest das
aktuelle Android-Recht; ein positiver Rückruf speichert keine Aufnahmebefugnis.
Prozessweit eindeutige, nicht umlaufende Anfragecodes im Bereich 16000–32767
verhindern, dass ein älterer Rückruf eine neuere Anfrage abschließt. Erschöpfung,
fehlender Resume-Zustand, konkurrierende Anfrage und geschlossener Besitzer
erzeugen keine neue Systemanfrage. Zerstören schließt den Zustand endgültig.
Leere oder falsche Ergebnisse werden nicht als Zustimmung gewertet.

Eine 100-ms-Abfrage läuft nur während einer ausstehenden Anfrage und endet mit
deren Ergebnis. Resume aktualisiert den angezeigten OS-Status. Es gibt keine
ständige Berechtigungsabfrage im Ruhezustand. Android kann den Prozess nach einem
Rechteentzug beenden; ein solcher OS-Kill ist kein nachgewiesener geordneter
Abschluss der Medienbesitzer. Grundlage:
[Android-Berechtigungsanfragen](https://developer.android.com/training/permissions/requesting).

Drei portable Java-Prüfgruppen verwenden den tatsächlichen Zustandshelfer:
OS-Status statt Rückrufautorität, doppelte/verspätete/falsche Ergebnisse,
Wiederholung nach Ablehnung oder Fehler sowie getrennte Activity-Generationen
und Schließen. Dazu bestehen drei Kamera- und drei Audioinventargruppen sowie
181 reguläre Rust-Clienttests und die separat aktivierte endliche Sample-/
Paketprobe. Diese Prüfungen ersetzen keine Camera2-Sitzung.

Die Laufzeitprüfung und ihre Grenzen werden in `verification.md` und im lokalen
Bericht `work/task155-android-camera-permission-verification.json` festgehalten.
Camera2-Aufnahme, Formataushandlung, Zeitbasis, begrenzte Queues und tatsächliches
Schließen mit Join müssen umgesetzt sein, bevor die Kameraauswahl freigegeben
wird. Physische Geräte und andere Android-API-Stufen bleiben separat abzunehmen.

Am 06.11.2026: signierte APK
`bc5adbf7376947e6ab87fa1336e5d30d38c7201c798505673a5a572ba6cd9ba1`,
56.836.730 Bytes, regulär aktualisiert. Neun ZIP-CRCs, ARM64-ELF, 16-KiB-
Ausrichtung und Activity-Einstiege unabhängig geprüft. Manifest, Dex und native
Bibliothek geändert, drei übrige Nutzdaten bytegleich. 631 Compilerbelege mit
opt0 außer SHA2 opt3, Debug-/Overflowprüfungen aktiv, Produkt-Profiler aus.
534 Eingaben, fünf geändert und zwei ergänzt, Quellenhash
`38d0154a9dcfaaf30113d98e65ffd419217d4e2b31fb99df71eea7c562a2adbc`.

Eigener API36-AVD mit ARM64-Übersetzung und zwei Softwarekameras, Hostaudio aus:
Start ohne Anfrage oder Inventar. Bewusste Metadatenabfrage zeigt vier Ein-,
zwei Ausgänge und zwei Kameras bei verweigertem Kamerarecht. Danach tatsächlich
Systemdialog, Ablehnung, erneuter bewusster Versuch und „While using the app“:
Status jeweils korrekt, nach Grant Anfrageknopf deaktiviert. Kameraauswahl und
Quellen bleiben gesperrt. Zwei Kamerazeilen Hinten/Vorne und die folgende
Originalablage sind getrennt lesbar. Zehn Kameradienstprüfungen melden keine
aktiven Clients oder Connect-/Disconnect-Ereignisse; keine Kamera geöffnet.

Rechteentzug im Leerlauf beendet Prozess 2530. Androids Exit-Info nennt
`PERMISSION CHANGE`/`permissions revoked`; das ist kein geordneter Medien-Join.
Expliziter Neustart als Prozess 4723 zeigt verweigerten Zugriff ohne neue
Anfrage. Zusätzlicher kontrollierter OS-Grant bei Home und Rückkehr behält
Prozess 4723 und aktualisiert den Status auf erlaubt. Erneuter Entzug beendet
auch diesen Prozess. Abschließend Kamerarecht verweigert und nur dessen
`user-set`/`user-fixed`-Flags zurückgesetzt. Mikrofon bleibt unverändert
verweigert. Berechtigungsnutzungshistorie wird dadurch nicht gelöscht.

Alle 18 Räume, 671 Archivdateien, 52 Exportquellen, sieben Journal-/Zeigerdateien
und drei öffentliche ZIPs vor/nach dem Lauf bytegleich. Kein Raum/Take, keine
Ausgabe, Ablage-/Exportaktion, Fixture, IME-Änderung oder Koordinator. Anzeige
und Weiterleitung unverändert. Produkt/AVD/ADB normal beendet, exakte ADB-
Generation geprüft, Prozesse/Ports leer, keine Nachlauffrist abgelaufen.
SystemUI-ANR beim Boot mit Wait bestätigt; globaler Crashpuffer vor/nach Lauf
leer, 23 Produktlogs ohne Writer-/AAudio-Open-/Fatal-/Binding-Loop-Beleg.

Die erste Paketprüfung direkt nach Update fand noch keine materialisierte
CAMERA-Laufzeitzeile und brach ab. Nach dem ersten Appstart war sie vorhanden;
dieselbe Prüfung bestand. Kein Produktfehler daraus abgeleitet.
Eng begrenzte eigene APK-/ELF-/Test-/Cachedateien wurden verlustfrei komprimiert;
16 eindeutige Binärpfade danach mit unveränderter Größe und SHA geprüft, darunter
auch unveränderte Komprimierungsversuche. Nichts gelöscht oder verschoben.
Der 2-GiB-Start-/Buildschutz blieb aktiv. Bei SDK-Abschluss 1.711.665.152 Bytes
frei; vor jedem weiteren SDK-/Buildlauf erneut prüfen.

Nicht geprüft sind reale Kameraframes, Entzug während Aufnahme, Hotplug,
einmalige Grant-Ablaufzeit, erschöpfte Anfragecodes im Gerätelauf und erzwungene
CameraManager-Fehler/Leerlisten. Kein physischer/API26–35-/Apple-/normaler
Windowsfenster- oder Edge-Wärmenachweis. Bekannte Medien-/Speicherlücken und
das Gesamtticket bleiben offen.

Der folgende [NV12-Bildbaustein](android-camera-frame.md) wird separat an
Softwarekameras geprüft. Diese Probe benutzt eine eigene Test-Activity;
die Kameraauswahl im Produkt bleibt weiterhin gesperrt.
