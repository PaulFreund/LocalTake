# Android-Kameraübersicht

`CameraInventory` liest über `CameraManager.getCameraIdList()` die verbundenen
öffentlichen logischen Kameras und über `getCameraCharacteristics()` nur die
Objektivausrichtung. Die Abfrage öffnet keine Kamera und fordert kein Recht an.
Physische Teilkameras eines logischen Geräts werden nicht als zusätzliche direkt
öffnungsfähige Quellen ausgegeben. Die Liste bestätigt weder Verfügbarkeit für
eine neue Sitzung noch Formate, Parallelbetrieb oder Aufnahmequalität.
Grundlage: [CameraManager](https://developer.android.com/reference/android/hardware/camera2/CameraManager).

Höchstens 128 Einträge, Kennungen höchstens 256 UTF-16-Einheiten und 512 UTF-8-
Bytes. Fehlende, doppelte, überlange oder ungültig kodierte Kennungen werden
abgewiesen. Die eigene Rollenkennung `android-camera:` enthält kanonisches
UTF-8-Hex; das ist eine verlustfreie Kodierung, keine Anonymisierung. Sie bleibt
im Arbeitsspeicher und erscheint nicht in Anzeigetexten, Raumprofilen oder
eigenen Diagnosen. Rust prüft die Kodierung unabhängig. Anzeige: Ausrichtung
und eigene Nummer je abgeschlossener Liste; unbekannte Ausrichtung bleibt
ausdrücklich unbekannt. Es gibt keine Ersatzkamera.

Seit357 besitzt jede abgeschlossene Kameraliste einen
eigenen flüchtigen Freigabetoken für die normale Kameraauswahl ab API33. Neue
Abfrage, Listenwechsel oder UI-Ende entwerten die vorige Wahl dauerhaft, auch bei
identischer Gerätekennung. Auswahl und einmalige Raumfreigabe öffnen kein Gerät;
der begrenzte [Quellenbesitzer](android-camera-source.md) prüft die tatsächlichen
Formate und Zeitbasis beim Vorbereiten beziehungsweise pro Bild. Die lesende
Liste allein belegt weiterhin keine Aufnahmefähigkeit.

Eine separate JNI-Ausnahmegrenze erhält die Audioübersicht, wenn der
Kameradienst nicht antwortet. Ein solcher Fehler wird als Einschränkung gezeigt.
Der vorhandene Abfragebesitzer begrenzt Wiederholungen und unterdrückt verspätete
UI-Ergebnisse beim Schließen. Der generische native Quellenkonstruktor bleibt
gesperrt; nur der ausdrückliche aktuelle Listen-/Raumfluss kann die getrennte
[Kameraberechtigung](android-camera-permission.md) mit der Quellenauswahl verbinden.
Metadaten und ein OS-Grant allein gelten nicht als Quellenzustimmung oder als
Nachweis der physischen Kameraqualität und Zeitbasis.

Für den isolierten Test-AVD erlaubt der Starthelfer zusätzlich ausdrücklich
`-SyntheticCameras`. Das setzt beide CLI-Kameramodi fest auf `emulated`; ohne
diesen Schalter bleiben sie `none`. Die geprüfte AVD-Grundkonfiguration bleibt
auf deaktivierten Kameras. Andere Kameramodi sind nicht als Parameter verfügbar;
Hostaudio bleibt aus. Android dokumentiert
[die Softwareemulation und den Vorrang der CLI-Option](https://developer.android.com/studio/run/emulator-commandline).
Dieser Testweg erlaubt keine Hostwebcam.

Portable Prüfungen verwenden die tatsächlichen Java-/Rust-Kodierer mit
synthetischen Kennungen, Unicode-/Surrogatgrenzen, Rollenverwechslung, fehlenden
Feldern, ungültigem UTF-8 und Budgets. Sie ersetzen keine Kamerasitzung oder
Geräteprüfung. Der Laufzeitnachweis und seine Grenzen stehen in
`work/task155-android-camera-verification.json` und `verification.md`.

Nachweis der vorherigen Metadatenstufe am 06.11.2026, vor Einführung des
Kameraberechtigungsdialogs: 181 reguläre Clienttests plus separat aktivierte endliche
Sample-/Paketprobe bestanden, insgesamt 182 Ausführungen. Drei Kamera- und drei
Audio-Java-Prüfgruppen bestanden. Kern unverändert seit früheren 334 Tests;
keine neue Kern-/Server-/Web-Suite.

APK `5650a29ebe756b849b7022daac6d096408e50db881fafdc83c3d42ed86d82bc2`,
56.730.234 Bytes, regulär aktualisiert. Neun ZIP-CRCs, ARM64-ELF, 16-KiB-
Ausrichtung und Activity-Einstiege unabhängig geprüft. Native Bibliothek und
Dex geändert, vier andere Nutzdaten bytegleich. 631 Compilerbelege mit bisherigem
Profil: opt0 außer SHA2 opt3, Debug-/Overflowprüfungen, kein Produkt-Profiler.
532 Eingaben, Hash
`9df6420c686543f4c5b87363a553a3821b957eaa1a030218a4baba599f106be7`.

Eigener API36-AVD/ARM64-Übersetzung mit zwei softwareemulierten Kameras, kein
Hostaudio: zunächst keine automatische Geräteabfrage. Bewusster Tastendruck
zeigt vier Audioeingänge, zwei Ausgänge und zwei Kameras „Hinten“/„Vorne“;
Wiederholung zeigt dieselben Zählwerte und Kamerazeilen. Die Kameraauswahl und
Freigabeschaltfläche sind deaktiviert. Metadatenhinweise und die folgende
Originalablage bleiben getrennt lesbar. Kameradienst vor/nach beiden Abfragen:
keine aktiven Clients oder Connect-Ereignisse. Kein Kamerarecht deklariert,
Mikrofonrecht abgelehnt, Quellen gesperrt, Ablage aus. Kein Raum geöffnet,
keine Aufnahme, Ausgabe, Fixture, IME-Änderung oder Koordinator nötig.

18 Räume, 671 Archivdateien, 52 Exportquellen, sieben Journal-/Zeigerdateien und
drei öffentliche ZIPs vor/nach dem Lauf bytegleich. Produkt und eigener SDK-Lauf
normal beendet; Prozesse/Ports leer, exakte ADB-Generation geprüft, keine
Nachlauffrist abgelaufen. Keine Komprimierung, Löschung oder Verschiebung.
SystemUI-ANR mit Wait bestätigt; globaler Crashpuffer vor/nach Produktlauf leer.

Das belegt die Metadaten-/UI-Anbindung an softwareemulierten Kameras. Aufnahme,
leere/fehlerhafte CameraManager-Ergebnisse im Gerätelauf, Hotplug, Entzug,
physische/API26–35-/Apple-/Windowsfenster- und Edge-Wärmeabnahme bleiben offen.
Die separate Kamera-Ausnahmegrenze ist kompiliert, aber nicht mit einem
erzwungenen CameraManager-Fehler im AVD geprüft.
