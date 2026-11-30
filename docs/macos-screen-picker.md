# Privater macOS-Systempicker

Stand: TASK-0155, Fortsetzung 219. Dieser Baustein wählt über Apples Systempicker genau ein Fenster oder einen Bildschirm und hält den gelieferten opaken SCContentFilter. Er erzeugt noch keinen SCStream und ist in der normalen Oberfläche nicht erreichbar. Er ist weder ein Bildschirmaufnahme- noch ein vollständiger Screen-Sharing-Nachweis.

## Verfügbarkeit und ausdrückliche Auswahl

Der private Einstieg benötigt einen MainThreadMarker, macOS 14 oder neuer, das vorhandene ScreenCaptureKit, dessen Klassen/Protokoll und die verwendeten Selektoren. Zuerst wird die OS-Version geprüft, dann das Systemframework zur Laufzeit geladen. Es gibt keinen starken ScreenCaptureKit-Link und keine Änderung am bisherigen Clientminimum 12.0. Fehlende Verfügbarkeit liefert einen Fehler. Apple nennt den Systempicker als empfohlenen Auswahlweg; die konkrete API beginnt auf dem Mac bei 14.0.

Die Anwendungssingleton-Auswahl darf weder bereits aktiv sein noch von einer eigenen Auswahl belegt werden. Die Konfiguration wird aus den bisherigen Defaults kopiert, damit vorhandene Ausschlüsse erhalten bleiben. Zulässig ist ausschließlich singleWindow (1) oder singleDisplay (16); Wechsel des ausgewählten Inhalts ist deaktiviert. Ein gewählter Filter muss den angefragten Stil Window (1) oder Display (2) melden. Filter, Fenster-/Displaytitel und IDs werden nicht gespeichert oder inventarisiert. Start und Resume öffnen keinen Picker.

## Besitz und Rückrufe

Ein Rückruf wird vor Retain und Hauptthread-Übergabe genau einmal für den erwarteten Picker ohne bereits zugeordneten Stream angenommen. Pro Anfrage kann höchstens ein Filter in der Hauptqueue liegen. SDK-Callbacks dürfen von beliebigen Threads kommen; Filtermethoden, gespeicherte Filter und Session-Abbau liegen beim Hauptthread. Der Transfer hält einen +1-Retain als opaken Zeiger, ohne SCContentFilter als Send zu deklarieren. Abbruch/Fehler schließen das Ergebnis; eine Übergabe nach Schließen veröffentlicht keinen Filter.

Jede Anfrage bekommt eine eigene nie wiederverwendete Observer-Wache. SDK removeObserver wird ausdrücklich nicht als Callback-Join behandelt. Die Wachen bleiben bis zum Prozessende gültig, auch bei TLS-Abbau. Dafür gilt eine konservative Grenze von 64 zugelassenen Anfragen pro Prozess; auch Abbrüche verbrauchen diesen Vorrat. Danach liefert der private Einstieg Limit. Das ist eine absichtliche vorläufige Betriebsgrenze, keine unbegrenzt wiederholbare Produktauswahl und keine Garantie über den internen Speicherbedarf des SDK. Eine Wache hält nach Abschluss keinen ausgewählten Filter. Falls die Hauptqueue nicht mehr abarbeitet, kann je historischem zugelassenem Vorgang ein bereits eingereihter Filter verbleiben.

Die erfolgreich entnommene Selection hält neben dem Filter die ganze Session mit aktivem Picker, Observer und Prozesszulassung. Ein künftiger Streambesitzer muss diese Selection bis zum tatsächlichen Stop, Entfernen und Drain halten. Bei Session-Abbau wird zuerst der Rückrufpfad geschlossen, dann der Observer entfernt und die eigene Aktivierung beendet. Frühere Defaults werden nur wiederhergestellt, wenn der aktuelle Getter noch das gehaltene installierte Konfigurationsobjekt liefert; ein fremder beobachtbarer Konfigurationswechsel bleibt erhalten. Getteridentität, SDK-Threading und reale Reihenfolge sind auf dem Mac zu prüfen. Alte Observer verweisen weiter auf ihren geschlossenen Vorgang; ein synthetischer Test beweist keine Quieszenz oder interne Ereigniszuordnung des Apple-Singletons. Objective-C-Ausnahmen oder blockierende SDK-Aufrufe werden dadurch nicht beherrscht.

## Geprüft und offen

Auf ENVY bestanden 49 ausgewählte Rustfälle: 15 neue Produktionslogikfälle für Verfügbarkeit, Zulassung, genau eine Übergabe, konkurrierende Rückrufe, Abbruch/Fehler, alte Vorgänge, besitzende Freigabe und Grenzen sowie 34 bestehende Berechtigungs-/Securityfälle. Keine ignoriert. Das Unitbinary enthält 595 Fälle; nur die genannten Gruppen wurden ausgeführt. Alle vier Cargo-Befehle und der Windows-Normalbuild bestanden. Der Client wurde nicht gestartet. Android wurde wegen ausschließlich Mac-/Testmodul-Änderungen nicht erneut gebaut; sein bisheriges tatsächliches Binary bleibt erhalten.

Der konkrete macOS-Rustpfad und die neue Objective-C-ABI-Fixture wurden auf ENVY weder mit Apple-SDK kompiliert noch ausgeführt. Die Fixture prüft nur Deklarationen und Zahlenwerte und startet keinen Picker. Das bestehende Mac-Skript enthält nun diese Fixture und die neue Testgruppe. Bei Zugang aus Frage #264 zuerst sh scripts/native-macos-devices-check.sh, optional --offline bei vorhandenem Cache, ausführen und tatsächliche SDK-/Rust-/Linkfehler beheben. Ein echter Mac-Pickerlauf benötigt eine ausdrückliche Nutzeraktion und spätere Freigabe im betroffenen Test.

Nächster unabhängiger Schritt ist ein privater SCStream-Besitzer mit der gehaltenen Selection, explizitem Start/Stop, begrenzten Bildleihen, echten Quellzeiten/Farben und korrektem Callback-Drain. Source/Control, Original-/Live-Anbindung, UI, gemischte Sessions und reale Mac-Abnahme fehlen für Screen Sharing weiter. Fragen #261 und #264 bleiben offen. Der Gesamtauftrag ist noch nicht zur Abnahme bereit.

## Primärquellen und Belege

- [Apple SCContentSharingPicker](https://developer.apple.com/documentation/screencapturekit/sccontentsharingpicker)
- [Apple Picker-Observer](https://developer.apple.com/documentation/screencapturekit/sccontentsharingpickerobserver)
- [Apple Picker-Konfiguration](https://developer.apple.com/documentation/screencapturekit/sccontentsharingpickerconfiguration-c.class)
- [Apple WWDC23: What's new in ScreenCaptureKit](https://developer.apple.com/videos/play/wwdc2023/10136/)
- [Generierte objc2-Deklarationen 0.3.2](https://docs.rs/objc2-screen-capture-kit/0.3.2/src/objc2_screen_capture_kit/generated/SCContentSharingPicker.rs.html) und [Stilwerte](https://docs.rs/crate/objc2-screen-capture-kit/0.3.2/source/src/generated/SCShareableContent.rs), nur gelesen; keine neue Abhängigkeit.

Lokale Belege: work/task155-macos-screen-picker-verification.json, build-results.json, research.json und eingefrorener source-snapshot-a1.json mit 812 Eingaben. Vorherige 805 Eingaben bleiben unverändert; zwei vorhandene Modul-/Prüfskriptdateien geändert, fünf Dateien ergänzt. Cargo.lock, Abhängigkeiten/Features, UI, Kamera-, Audio-, Encoder-, Worker-, Web- und Kernpfade bleiben erhalten. Keine Sensoren, Medien, Pakete, Signierung, Installation, Veröffentlichung oder Anhänge.
