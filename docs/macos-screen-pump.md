# Privater macOS-Slint-Dienst

Stand: TASK-0155, Fortsetzung 228. Pump bedient den vorhandenen [Controller](macos-screen-controller.md) über Slint-Timer auf dessen Loop-Thread. Die gesamte bestehende Picker-/Session-/Capture-/Codec-Kette bleibt erhalten. Es gibt noch keine normale UI-Anbindung, Fenster, Geräteinventur oder tatsächlich gestartete Quelle.

## Dienst und Leerlauf

Ein leerer Pump erzeugt nur Besitzer und Beobachter. Er öffnet kein Fenster, präsentiert keine Auswahl und startet keinen Timer. request und cancel merken die ausdrückliche Anforderung und planen einen einzelnen Dienstschritt. Eine bereits ausdrücklich beauftragte Steuerung wird beim Übernehmen in Pump ebenfalls weiter bedient. Alle SDK-Aktionen bleiben im vorhandenen Controller auf dessen Main-Besitzer; Timer-Callbacks führen keinen Join aus.

Solange Arbeit besteht, wird nach 50 ms weiter bedient; Closing/Retained verwendet 250 ms. Im Leerlauf stoppt der Timer vollständig. Diese Werte sind Dienstregeln, keine gemessene CPU-Verbesserung oder harte Latenzzusage. Native Methoden, kurze Datenmutex-Konkurrenz und Scheduling können länger dauern. Quelle und Encoder bleiben getrennt auf ihren bestehenden Besitzern; Main bedient deren SDK-/Selection-Fortschritt und tatsächliche Join-Übergaben.

## Eigentum bei Schließen

Der normale Timer hält nur einen Weak-Verweis auf den Besitzer. Gemeinsam geklonte Frontend-Handles halten einen gemeinsamen Frontend-Besitzer. Nach ausdrücklichem shutdown oder dem letzten Frontend-Drop schließt ein unwiderrufliches Main-Signal jede weitere Controller-Zulassung. Dieses Signal kann auch während eines ausgeliehenen Controller-RefCell gesetzt werden. request/current und die Übergänge nach take/prepare sowie vor einer nächsten Auswahl prüfen es; ein danach wartender Ersatz darf nicht neu starten. Reentrant angefragtes request/cancel meldet Busy, statt an derselben RefCell zu paniken.

Beim Abschluss übernimmt jeweils ein einzelner statischer Slint-Single-Shot-Callback den starken Besitzer. Der Besitzer hält keinen Handle dieses Callbacks; nach dessen Lauf wird genau ein nächster Schritt geplant, solange noch Arbeit besteht. Der normale Timer wird gestoppt. Damit gibt es keinen starken Besitzer-/Callback-Zyklus. Der konfigurierte Slint-1.18.1-Timer hält selbst nur eine List-/Slot-Kennung; die Quellenprüfung fand keinen versteckten starken Kontextverweis im Timerhandle.

Die vorhandene Session bleibt bis zu tatsächlicher SDK-/Selection-Freigabe, Source-Join, Codec-Zerstörung und Encoder-Join erhalten. Closing, Retained oder ein blockierter Destruktor genügen nicht. Der Slint-Loop muss währenddessen weiterlaufen. Ein geplanter Callback ist kein Nachweis, dass er künftig noch ausgeführt wird.

Observer hält ausschließlich eine kurze Mutex mit klonbaren Rust-Zustandsdaten und kann von einem anderen Thread gelesen werden. Er hält keinen SDK-Besitzer oder Frontend-Handle. ended wird nur nach einem Schließschritt ohne verbliebene bekannte Controller-Arbeit gesetzt. Wird ein unbedienter Callback bei Slint-Kontextabbau zerstört, meldet der Besitzer dropped und beendet servicing; ein fehlender Endnachweis bleibt fehlend. Die bisherigen Controller-/Session-Drops behalten ihre nativen Retirement-Pfade.

ended ist kein allgemeiner Prozess-/SDK-Shutdown-Beleg: Ein Auswahl-/Vorbereitungsfehler ohne zurückgegebene Session liefert weiterhin keinen zusätzlichen Beweis für die vollständige native Konstruktor-Rückabwicklung. Diese bleibt in den vorhandenen Retirement-Pfaden. Ebenso müssen Raum-/Session- und andere Besitzer eigene Abschlussbarrieren erfüllen. Pump ruft niemals quit_event_loop oder ein erzwungenes Freigeben auf.

## Tatsächliche Prüfung

222 ausgewählte Rustfälle bestanden, ohne ignorierte Fälle: 157 Screen- und 65 Encoderfälle, davon 13 neue plus alle 209 bisherigen. 776 Unitfälle inventarisiert; keine volle Suite. Jeder neue Timerfall setzt auf einem eigenen Rust-Thread einen synthetischen Slint-Platform-Besitzer mit vorgerückter Uhr ein. Die echten Timer werden über die öffentliche Slint-Aktualisierung ausgelöst. Der Window-Adapter verweigert Fenster; jeder Fall prüft null Erzeugungsaufrufe. Keine normale Anwendung oder native Fensterumgebung wurde gestartet.

Die Fälle verwenden weiterhin vorhandene Registry/Gate/Pending, synthetischen SDK-/Pool-/Clock-Treiber, tatsächliche Source-/Encoderworker und beide wirklichen Rust-Joiner. Die nicht sendbare Rc-Session entsteht auf ihrem Encoderthread. SPS kommt aus dem bestehenden unabhängigen Bitschreiber, Access Units bleiben Struktur-Stubs. Die synthetische Slint-Uhr ist unabhängig von den echten Instant-Quellzeiten und beweist weder physische Uhrgenauigkeit noch GPU-/Display-/Peerverhalten.

Geprüft: kein Leerlauftimer, verzögerte Auswahl, vollständiger Capture-/Codec-/Stop-Pfad, tatsächliche Selection-Freigabe und blockierter Destruktor nach letztem Frontend-Drop, geklonte Frontends ohne Referenzzyklus, abgewiesener Ersatz nach Shutdown, Borrow-Konkurrenz, 250-ms-Abschlussdienst ohne Tick vor Frist, asynchroner Encoderfehler, Freigabewechsel ohne Neustart, Übernahme eines beauftragten Controllers und unwiderrufliches Schließen innerhalb von take. Ein eigener Fall lässt einen Retained-Mock beim tatsächlichen Slint-Thread-/Kontextabbau offen und prüft anschließend threadübergreifend dropped ohne ended.

A1 friert 844 Eingaben ein und besteht beide Testgruppen, Windows-Normalbuild und ganzen Wrapper. Drei Cargo-Befehle erfolgreich; keine Compiler-, Laufzeit-, Helfer-, Patch- oder lokalen Lesefehler dieser Fortsetzung. Tatsächliches neues Unitbinary lokal gesichert; normaler Build fresh:true und bytegleich zum erhaltenen tatsächlichen Binary aus Fortsetzung 224, nicht gestartet. Warnungsüberschriften 12/12/3 unverändert. Neun Abschlussprüfungen und Dokumentformat/Indexpräfixe bestanden. Nach Erfolg kein wiederholter oder breiterer Cargo-Lauf.

Änderungen: zwei Moduldeklarationen sowie das gezielte Controller-Schließsignal mit Zulassungsprüfungen, zwei neue Dateien; 839 frühere Eingaben exakt erhalten. Frühere Testkörper bleiben erhalten. Tatsächlicher nativer Picker, Source, Session, Worker, SDK, Uhr, Farbe, SPS, Kern, Abhängigkeiten und kompletter Cargo.lock bleiben unverändert. Geschützte Dateien sowie alle früheren Fehler-/Quellen-/Binärstände bleiben erhalten. Kein Android-Neubau; früherer tatsächlicher ARM-Stand erhalten.

## Noch offen

Native Mac-Kompilierung mit Rust/SDK/ABI/Link und tatsächlicher MainThread-/Picker-/SCK-/VT-/SPS-/Dekodier-/Farb-/Transportnachweis fehlen. Headless-Timerprüfungen gelten nicht als reale Mac-Oberfläche, Latenz-, CPU- oder Geräteabnahme. Echte Ordner-/Pixel-Thermik, iOS- und übrige Paritäts-/Mischsitzungsnachweise bleiben offen. Live-Stats und gehaltene Live-Bilder sind keine Originalverlust- oder Peer-Quittungsbelege.

Nächster unabhängiger Schritt: schmaler privater Slint-Befehl-/Statusadapter mit vorhandenen Screen-UI-Eigenschaften und Pump. Auswahlart/Profil ausdrücklich übergeben, Auswahl/Capture/Live-Ausgabe/Closing/Retained/Fehler unterscheiden und den Livepfad nicht als Originalaufnahme-bereit darstellen. Pump-Abschluss mit den bestehenden Raum-/Session-Barrieren verbinden. Normale UI bleibt bis zur notwendigen realen Mac-Abnahme gesperrt. Bei Antwort #264 zuerst sh scripts/native-macos-devices-check.sh auf dem bereitgestellten bestehenden Mac; #261 bleibt offen. Gesamtauftrag Todo und noch nicht abnahmereif.

Primärquellen: [Slint-1.18.1-Timer](https://docs.rs/slint/1.18.1/slint/struct.Timer.html), [Timerquellen derselben Version](https://docs.rs/i-slint-core/1.18.1/src/i_slint_core/timers.rs.html), [Slint-Platform](https://docs.rs/slint/1.18.1/slint/platform/trait.Platform.html). Lokale Belege: work/task155-macos-screen-pump-verification.json, build-results.json, research.json und source-snapshot-a1.json. Keine Anhänge.
