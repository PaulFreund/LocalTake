# Private macOS-Picker-/Session-Steuerung

Stand 13.11.2026, TASK-0155 /377. Der bestehende Controller und Main-Pump bedienen inzwischen die normale Slint-Steuerung. Ein zusätzlicher ausdrücklicher request_preview nimmt ausschließlich den festen 320×180/5fps-Plan an und benötigt keine Livefreigaberevision. Die aktuelle Wunsch-ID, Raum-Lease und Shutdownsignale begrenzen seine Lebensdauer. Die aktive Variante besitzt entweder die bisherige Live-Session oder genau eine Source für lokale Vorschau; die lokale Variante erzeugt keinen Codec oder Publisher.

Auswahl, Quelle und tatsächlicher Workerabschluss behalten dieselben Main-/Retirementpfade. Ein neuer Wunsch fordert Vorgängerstop an und wartet auf dessen wirklichen Gesamtabschluss. Der ausdrückliche Originalübergang verwendet auch von einer lokalen Vorschau die eigene Originalfreigabe und veröffentlicht deren Vorgängerabschluss erst nach dem Join. Channel.ready bezeichnet eine unbenutzte Freigabe, nicht den Abschluss einer Auswahl oder des Vorgängers; UI-Pending und Channel.predecessor unterscheiden diese Zustände.

391 verschiedene gezielte portable Rust-Fälle bestanden, darunter zwölf neue; drei bestehende optierende Fälle bleiben ignoriert. Alle 1295 bisherigen Testnamen sind erhalten, Inventar 1307. Der normale unsignierte Mac-ARM64-Build, die SDK-Fixture und der tatsächlich abgewartete Worker bestehen mit Exit 0. Mindestziel macOS 12.0, SDK 27.2, Fixtureziel 14.0, strikter FFI-Pass und 26 verbleibende Cargo-Warnungen. Windows-/Android-/iPhoneOS-Normalbuilds behalten 376-Herkunft, der Simulator 371-Herkunft. Das sind keine ausgeführten Apple-Callbacks, reale Bildschirmaufnahme oder Last-/Geräteabnahme.

Aktueller Umfang: [Parität](native-parity.md), Fortsetzung work/task155-turn377-checkpoint.json. Die folgende ursprüngliche Beschreibung vor dem normalen UI-Pfad bleibt historisch.

## Historischer Stand 227: ursprünglicher privater Controller


Stand: TASK-0155, Fortsetzung 227. Ein privater Controller verbindet den vorhandenen [Picker](macos-screen-picker.md) mit der [Session](macos-screen-session.md). Die native Anbindung ruft ausschließlich bestehende Picker-/Selection-/Session-Methoden auf. Es gibt noch keinen normalen UI-Pfad oder Timer; kein Picker, Display oder Apple-SDK wurde gestartet.

## Ausdrückliche Anforderung

request prüft exakten Plan, Encoder-Settings und Ursprung sowie die bereits aktivierte Screen-Freigabe. Es erzeugt eine neue UUID mit der bestehenden Abhängigkeit und merkt die genaue Freigaberevision. Es öffnet keinen Picker. Erst progress auf main präsentiert die Auswahl. Eine vorhandene Auswahl wird nur aus ihrem konkreten Besitzer abgefragt; UUID, Kind und Revision müssen zum aktuellen Wunsch passen. Nach Vorbereitung wird vor explizitem Session-Start erneut geprüft. Eine während take oder prepare geänderte Freigabe startet keinen SDK-Capture-Aufruf.

Ein Controller hält höchstens einen Picker oder eine Session und einen neuesten Ersatzwunsch. Die Auswahl behält die bisherige konkrete Lease; keine Fensterkennungen, Titel oder Filter werden als allgemeines Inventar gespeichert. UUIDs unterscheiden auch mehrere Controller. cancel mit einer veralteten oder fremden ID hat keine Wirkung. Geschlossene alte Gates können verspätete Ergebnisse nicht in eine Ersatzanforderung einbringen; bestehende stabile native Observer-Guards bleiben unverändert.

## Ersatz und tatsächliche Freigabe

Ein neuer gültiger Wunsch fordert sofort Stop der alten Session an und ersetzt nur den wartenden Wunsch. Der konkrete alte Besitzer bleibt erhalten und wird auf main weiter bedient. Solange Source oder Encoder Closing/Retained sind, wird kein neuer Picker präsentiert. Native Done ohne tatsächliche Selection-Freigabe oder ein blockierter Codec-Destruktor genügen nicht. Erst der vorhandene Session-Gesamtabschluss mit tatsächlicher SDK-/Selection-Freigabe und beiden wirklichen Joins erlaubt das Drop des alten Besitzers vor dem nächsten Picker.

Bei Abbruch, Pickerfehler, falschem Auswahltyp, Vorbereitungsfehler, Freigabewechsel oder asynchronem Sessionfehler gibt es keinen automatischen Neuversuch. Eine neue Auswahl braucht wieder request. Bei Änderungen während eines bereits zugelassenen SDK-Aufrufs kann dieser auslaufen; Prüfungen und SDK-Zulassung sind keine globale atomare Operation. Es gibt keine harte Stop-Latenz oder Hintergrundaufnahmegarantie.

view enthält den konkreten Besitzer mit Picking oder getrenntem Session-Status, eine wartende ID und das zuletzt abgeschlossene Ergebnis. Es ist kein atomarer Medienzustand und kein dauerhaftes Verlaufsprotokoll. Source- und Encoderfehler bleiben in Session-Status getrennt sichtbar. Ein Ended-Ergebnis ohne Session-Status bezeichnet einen vor der Session abgeschlossenen Auswahl-/Vorbereitungsversuch; es beweist keine neue SDK-Rückabwicklung oder einen Join. Bestehende native Konstruktoren behalten ungeklärte Besitzer in ihren bisherigen Retirement-Pfaden; ein späterer Picker kann bis zur tatsächlichen Freigabe Busy melden.

Controller-Drop verwirft den Ersatzwunsch, schließt den konkreten wartenden Picker und fordert gemeinsamen Session-Stop an. Die tatsächlichen Besitzer/Handles bleiben in den vorhandenen Retirement-/Joiner-Pfaden; ein vorher entnommenes Session-Handle kann ihren späteren Abschluss beobachten. Drop aktiviert keinen wartenden Ersatz. Retained bleibt eine tatsächliche offene Eigentumsfrage und wird durch keinen erfundenen Timeout-Abschluss ersetzt.

## Tatsächliche Prüfung

209 ausgewählte Rustfälle bestanden ohne ignorierte Fälle: 144 Screen- und 65 Encoderfälle, davon 16 neue plus alle 193 bisherigen. 763 Unitfälle inventarisiert; keine volle Suite. Der synthetische Picker verwendet bestehende Registry/Gate/Pending und führt ihre konkrete Auswahl-Leihe bis in den Test-Capture-Treiber. Source, Konverter, Session, Encoderworker und beide tatsächlichen Rust-Joiner bleiben die Produktionsimplementierungen; die Rc-Session entsteht auf ihrem echten Encoderthread. SPS stammt aus dem bisherigen unabhängigen Bitschreiber; Access Units sind Struktur-Stubs. Die Auswahl-Leihe im Test modelliert Controller-Zulassungsreihenfolge, kein tatsächliches Apple-Callback-/MainThread-/Displayverhalten.

Geprüft: keine implizite Auswahl, Start erst nach passender Auswahl, Abbruch vor Präsentation und bei offenem Callback, verspätete alte Ergebnisse, UUIDs aus anderen Controllern, Ersatz nach tatsächlicher Selection-Freigabe und beiden Komponenten, blockierte Codec-Zerstörung, native Retained-Besitzer, nur neuester Ersatzwunsch, Freigabewechsel während Auswahl/Vorbereitung, Picker-/Vorbereitungs-/asynchrone Sessionfehler, Drop bei wartendem Ersatz und ungültige Profile. Nach Erfolg wurde Cargo nicht wiederholt oder breiter getestet.

A1 friert 842 Eingaben ein und besteht beide Testgruppen, Windows-Normalbuild und ganzen Wrapper. Drei Cargo-Befehle erfolgreich, keine Compiler-/Laufzeitfehler. Tatsächliches neues Unitbinary lokal gesichert; normaler Build fresh:true und bytegleich zum erhaltenen tatsächlichen Binary aus Fortsetzung 224, nicht gestartet. Warnungsüberschriften 12/12/3 unverändert. Zwei Berichtshilfen scheiterten: eine falsche Textannahme im Generator und ein durch den gleichzeitigen Lesehandle abgewiesener Schreibversuch. Fehler und Helferstände sind erhalten; korrigierte geschlossene Dateiverarbeitung verändert weder eingefrorene Quellen noch Cargo-Ausgaben. Neun Abschlussprüfungen und Dokumentformat/Indexpräfixe bestanden.

Zwei frühere Moduldeklarationen ergänzt, zwei neue Dateien; übrige 838 Eingaben und frühere Implementierungs-/Testkörper erhalten. Tatsächlicher nativer Picker, Source, Session, Worker, Uhr, Farbe, SPS, Kern, Abhängigkeiten und kompletter Cargo.lock bleiben unverändert. Vorherige Fehler-/Quellen-/Binärstände und geschützte Dateien bleiben erhalten. Kein Android-Neubau; früherer tatsächlicher ARM-Stand erhalten.

## Noch offen

Mac-Rust-/SDK-/ABI-/Link, reales Picker-/SCK-/VT-/SPS-/Dekodier-/Farb-/Transportverhalten und Apple-MainThread-Abnahme fehlen. Die native Anbindung ist Quellimplementierung, kein geprüfter Mac-Build. Echte Ordner-/Pixel-Thermik, iOS- und übrige Paritäts-/Mischsitzungsabnahme bleiben ebenfalls offen. Stats und flüchtige Live-Haltebilder sind keine Originalverlust- oder Peer-Quittungsbelege.

Als Nächstes den vorhandenen privaten Controller an einen schmalen Slint-Mainloop-Besitzer anbinden: ausdrücklich anfordern/abbrechen, Auswahl/Start/Stop/Freigabe weiterbedienen und schließende Besitzer über Ersatz und Shutdown ohne Referenzzyklen halten. Leerlaufdienst beenden und Wake-/Shutdown-Eigentum ausdrücklich prüfen. Bestehende Picker-/Capture-/Codec-Kette wiederverwenden; normale UI und tatsächliche Quellen erst nach notwendiger realer Mac-Abnahme aktivieren. Bei Antwort #264 zuerst sh scripts/native-macos-devices-check.sh auf dem bereitgestellten bestehenden Mac; #261 bleibt offen. Gesamtauftrag Todo, noch nicht abnahmereif.

Primärquellen: [Apple SCContentSharingPicker](https://developer.apple.com/documentation/screencapturekit/sccontentsharingpicker), [Rust JoinHandle](https://doc.rust-lang.org/std/thread/struct.JoinHandle.html). Die Apple-Webseite verlangte JavaScript und ihr Markdown-Abruf wurde vom Webwerkzeug abgewiesen; daraus wurde keine neue SDK-Annahme abgeleitet. Bestehende lokale Bindungen wurden wiederverwendet. Lokale Belege: work/task155-macos-screen-controller-verification.json, build-results.json, research.json und source-snapshot-a1.json. Keine Anhänge.
