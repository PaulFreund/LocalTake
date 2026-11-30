# iOS: ausdrückliche interne Original- und Exportablage

Fortsetzung 252 von TASK-0155. Die gemeinsame Rust-/Slint-Strecke wird
weiterverwendet. Die Foundation-Zielzweige sind auf ENVY nicht für iOS
kompiliert; ein Windows-Lauf der gemeinsamen Bedienung ist kein Apple-Nachweis.

## Auswahl und Persistenz

Das Profil und seine Sperren bleiben in Application Support. Foundation liefert
den Documents-Ordner der aktuellen App. Erst die Schaltfläche „Interne
Originalablage verwenden“ legt darunter `LocalTake/originals` an und übergibt
die Auswahl an den vorhandenen `Command::Archive`. Dabei bleiben dessen
Schreibprobe, Archivlease, Katalog und atomare Auswahlpersistenz beteiligt.
Die UI legt kein Original an und startet keine Aufnahme.

Der ausdrücklich konfigurierte Store speichert diese Wahl als Version 2 mit
`location: "appPrivate"` und ohne absoluten Pfad. Beim nächsten Start löst er
genau diese vorher gewählte interne Ablage im aktuellen Container auf. Sie
muss bereits existieren und ein gewöhnlicher kanonischer Ordner sein. Fehlt
sie oder ist sie gesperrt, bleibt sie nicht verfügbar; es wird kein leerer
Ersatz hergestellt. Das Ausschalten der Ablage erhält sämtliche Dateien.

Version 1 für bisherige Desktop-/Android-Profile bleibt erhalten, einschließlich
der bisherigen serialisierten Bytes. Ein iOS-Profil deutet eine alte absolute
Auswahl nicht automatisch als interne Ablage um. Die alte Auswahldatei bleibt
bis zu einer ausdrücklichen neuen Auswahl oder dem Ausschalten unverändert.
Ein so konfigurierter Core weist andere Pfade ab, bevor er die aktuelle
Archivlease freigibt oder einen anderen Ordner öffnet.

„App-Exportordner verwenden“ legt separat `LocalTake/exports` an. Das wählt
nur das Ziel; erst die vorhandene Exportaktion startet den Dateijob. Das Ziel
wird bei jedem App-Start erneut ausdrücklich gewählt und ist auf iOS nicht
als freies Desktop-Pfadfeld editierbar. Ein abweichender programmgesteuerter
Zielwert wird vor dem Auftrag verworfen. Laufender Raum, Dateiarbeit,
Ordnerdialog, Dokumentexport und schließender UI-Besitzer verhindern eine neue
private Auswahl. Es gibt keine zusätzliche Pollschleife.

## Dateien und Grenzen

Neue eigene Ordner erhalten unter Unix Modus 0700. Die Auflösung des
Documents-Ankers selbst ist lesend; bei fehlendem Anker gibt es keinen
HOME-/Cache-/Temp-Ersatz. Jeder neu gewählte Unterordner wird auf gewöhnlichen
Verzeichnistyp und kanonischen Pfad geprüft. Bestehende Dateien und
Verknüpfungen werden nicht überschrieben. Die eigentlichen Archiv- und
Exportarbeiter behalten ihre bisherigen Datei-/Prüfsummen-/Konfliktprüfungen.
Das ist keine allgemeine Zusicherung gegen beliebige gleichzeitige Änderungen
durch andere Dateibesitzer.

Die neue Auswahl ist eine interne App-Ablage. Externe Dokumentauswahl,
Security-Scopes, Files-/Share-Export und deren Unterbrechungen sind noch offen.
Es werden keine Dateifreigaben oder Backup-Ausschlüsse still aktiviert.
App-Datenlöschung und Deinstallation können diese Dateien entfernen; ein
synthetischer Containerwechsel beweist keine iOS-Backup-Wiederherstellung.
Nie dauerhaft gespeicherte Aufnahmeenden bleiben weiterhin nicht rettbar.

Apple beschreibt Documents als Platz für Nutzerdaten und Application Support
für interne Hilfsdaten. Der aktuelle Foundation-Pfad wird über die bereits
verwendete Systemsuche aufgelöst.
[Apple File System Programming Guide](https://developer.apple.com/library/archive/documentation/FileManagement/Conceptual/FileSystemProgrammingGuide/FileSystemOverview/FileSystemOverview.html),
[Apple DocumentsDirectory](https://developer.apple.com/documentation/foundation/filemanager/searchpathdirectory/documentdirectory).

## Zielgerichtete Prüfung

Die neuen Corefälle verwenden echte Store-, Archiv-, Actor- und Exportdateien
mit begrenzten synthetischen Originalen. Geprüft werden ausdrücklich gespeicherte
logische Auswahl, unveränderte V1-Daten, fehlerhafte Auswahlformen, fehlende
Konfiguration, gesperrte/fehlende Ablage und Abweisung fremder Ziele. Ein
kopierter eigener Container muss mit unveränderten Raum-/Teilnehmeridentitäten,
Originalen und Auswahldaten wieder öffnen und wiederholt exportieren.

Der zusätzliche Windows-Slint-Prüflauf verwendet die tatsächlichen Callback-
und Core-Dateiwege. Er prüft fehlende automatische Auswahl, die fünf
Zulassungsbarrieren, die ausdrückliche Exportwahl, fremde Zielwerte, exakte
F32-WAV-Nutzdaten und wiederholten Export bei erhaltenen Originalen. Danach
werden Core-/Dateibesitzer gejoint und die Profil-/Archivleases erneut geöffnet.
Keine Kamera, kein Mikrofon und kein Netzwerk werden dabei geöffnet.

Tatsächlich ausgeführte Kommandos, Ergebnisse und unveränderte frühere
Nachweise stehen im lokalen Abschlussbericht
`work/task155-ios-archive-verification.json`. Keine Apple-Kompilierung,
Signierung, Installation oder echte Dateidialog-/Geräteabnahme wird daraus
abgeleitet. Bei Zugang aus Frage #264 zuerst
`sh scripts/native-macos-devices-check.sh` auf dem bereitgestellten Mac,
danach den echten zielbezogenen iOS-SDK-/Rust-/ABI-/Linkcheck.

## Fortsetzung 253: iOS-Dateikopie

Die ausdrückliche Auswahl fertiger privater Exportdateien und ein UIKit-Copy-Adapter sind im Quelltext ergänzt. Ein eigener Dokumentvorgang hält die Quelle bis zum Picker-Abschluss und sperrt neue Core-Aktionen. Einzeldateien werden als Kopie gewählt; kein allgemeiner externer Verzeichniszugriff oder vollständiges ZIP-Paket. Zurückgelieferte URLs werden nicht geöffnet oder gespeichert. Apple-SDK-/Rust-/ABI-/Link- und reale Provider-/Cancel-/Lifecycle-Abnahme bleiben offen. Der bisherige Verlauf oben bleibt als datierter Stand erhalten. Details und Grenzen: [ios-documents.md](ios-documents.md).
