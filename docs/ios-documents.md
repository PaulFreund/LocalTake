# iOS: fertige Exportdateien kopieren

Fortsetzung 253 von TASK-0155. Der UIKit-Adapter ist Quellimplementierung;
Apple-SDK-/Rust-/ABI-/Linkprüfung und tatsächliche iOS-Bedienung stehen noch aus.
Windows prüft die gemeinsame Slint-/Datei-/Besitzerstrecke mit synthetischen Daten.

Nach einem fertigen Export in den ausdrücklich gewählten App-Exportordner zeigt
„Fertige Exportdateien anzeigen“ nur dessen aktuellen Ergebnisordner an. Der
Nutzer wählt eine Datei und danach „Dateikopie speichern unter …“. Weitere
Dateien werden einzeln gesichert; es wird kein vollständiges ZIP-Paket zugesagt.
Relative Unterpfade bleiben als Auswahlbeschriftung sichtbar; UIKit erhält die
ausgewählte Datei mit ihrem ursprünglichen Dateinamen.

Die Auswahl liest ausschließlich Metadaten dieses Unterbaums: höchstens 512
Einträge, 256 Dateien und zehn Unterordnerebenen. Fehlende, leere, fremde oder
nicht gewöhnliche Pfade, Symlinks/Reparsepunkte und veränderte Auswahlmetadaten
werden abgewiesen. Keine Mediendatei wird dafür vollständig eingelesen oder
gehasht. Vor dem Picker wird erneut geprüft und ein tatsächlicher Dateihandle
geöffnet. Das ersetzt keinen Schutz vor beliebigen gleichzeitigen Dateischreibern.

Der Adapter präsentiert `UIDocumentPickerViewController` am tatsächlichen
Slint-UIKit-Fenster und dessen aktiver Scene. Er verwendet ausschließlich
`initForExportingURLs:asCopy:YES`. UIKit erstellt die Kopie am ausdrücklich
gewählten Ziel; LocalTake verschiebt oder löscht die App-Datei nicht. Die
schwache Delegate-Verknüpfung zeigt auf den gehaltenen Picker selbst. Fenster,
Scene und persistenter Slint-Handle bleiben bis zum Abschluss gehalten.

Ein Ergebnis allein gibt den Vorgang noch nicht frei: Delegate-Meldung und
tatsächliches Verschwinden/Abschluss der eigenen Dismissal müssen vorliegen.
Die kleine Unterklasse beobachtet dafür `viewDidDisappear:` und ruft zuerst
UIKit auf. Bloßes Verdecken oder Background ist keine abgeschlossene Dismissal.
Die explizite UIKit-Abbruchaktion bleibt verfügbar; interaktives Wegwischen ist
gesperrt. Wiederholte oder veraltete Rückrufe gehören nur zum alten Vorgang.
Alle UIKit-Objekte und `Rc`-Besitzer bleiben am Hauptthread; keine UIKit-Zeiger
werden an Datei-/Raumarbeiter übergeben. Keine RefCell-Leihe bleibt über einen
UIKit-Aufruf, Rückruf oder native Freigabe offen.

Während des Vorgangs sperren Slint und der gemeinsame Submit-Einstieg neue
Raum-/Dateiaktionen. Trennen, Core-Shutdown und Abbruch bleiben zulässig. Die
App-Schließaktion wartet auf die Picker-Freigabe, bevor die Ereignisschleife
endet. Eine Systemunterbrechung bleibt in der vorhandenen Lifecycle-Generation
sichtbar; ein danach eintreffendes Ergebnis wird nicht als neuer Erfolg
ausgegeben. Es gibt keinen automatischen Picker oder Export nach Rückkehr.
Ein bereits vom Provider erstelltes Ziel wird bei Abbruch nicht entfernt; die
Bedienung fordert dann zur Zielprüfung auf. Ein harter OS-Prozessabbruch kann
keinen späteren Delegate-Abschluss garantieren.

Zurückgelieferte externe URLs werden weder geöffnet noch in Pfade umgewandelt,
gespeichert oder erneut als Ziel verwendet. Es gibt deshalb keinen erworbenen
Security-Scope und keinen Bookmark, der später freigegeben werden müsste.
Ein künftiger Open-/Move-/Verzeichniszugriff braucht die von Apple verlangte
Security-Scope-, Koordinations- und Persistenzstrecke. Diese Arbeit ist hier
nicht enthalten. Eine Picker-Erfolgsmeldung ist außerdem kein eigener
Prüfsummenvergleich der externen Zieldatei; der Status benennt diese Grenze.

Die vorhandene interne Originalauswahl, logische ArchiveChoiceV2, Store-/Archiv-
Leases und ursprünglichen Medien bleiben erhalten. Es gibt keine zusätzliche
Polling-Schleife, Dateifreigabe, Backup-Ausnahme, Aufnahme oder Netzwerkverbindung.

Offizielle Verträge und versionsgebundene objc2-/Slint-Quellen wurden vor der
Implementierung geprüft:

- [Apple: Exportinitialisierung mit asCopy](<https://developer.apple.com/documentation/uikit/uidocumentpickerviewcontroller/init(forexporting:ascopy:)>)
- [Apple: UIDocumentPickerDelegate](https://developer.apple.com/documentation/uikit/uidocumentpickerdelegate)
- [Apple: Dismissal-Abschluss](<https://developer.apple.com/documentation/uikit/uiviewcontroller/dismiss(animated:completion:)>)
- [Apple: externe Dokumente und Security-Scopes](https://developer.apple.com/documentation/uikit/uidocumentpickerviewcontroller)

Der bestehende echte Apple-Headercheck enthält die verwendeten Picker-,
Delegate-, UIViewController- und BOOL-Signaturen. Er wurde auf ENVY nicht
ausgeführt. Bei Zugang aus Frage #264 zuerst
`sh scripts/native-macos-devices-check.sh` auf dem bereitgestellten Mac,
danach SDK-/Rust-/ABI-/Linkprüfung und reale Copy-/Cancel-/Background-/Close-
Versuche mit Files und einem vorhandenen Dokumentprovider. Kein Build oder
Windows-Prüflauf wird als tatsächliche iOS-Dateifreigabe ausgegeben.
