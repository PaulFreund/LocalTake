# macOS-Worker-Joins beim Rückbau

Stand: TASK-0155, Fortsetzung 231. Der private Abschlussstatus ergänzt den [Auswahl-/Filterbeleg](macos-screen-quiescence.md) um die tatsächlichen Joins der Source- und Encoderworker. Dadurch bleiben Worker aus fehlgeschlagener Vorbereitung auch dann sichtbar, wenn keine Session an den Controller zurückgegeben wurde.

## Vor dem Start reservieren, nach dem Join freigeben

Die vorhandene Registry erhält einen Worker-Zähler. Zulassung und ausdrückliche Schließsperre verwenden dieselbe kurze Mutex. Vor OS-Thread-Erzeugung wird ein Beleg reserviert; neue Erzeugung nach der Sperre wird abgewiesen. Weder Factory, OS-Erzeugung noch Join laufen unter dieser Mutex. Ein bestätigter Fehler ohne erzeugten Thread gibt nur seine Reservierung zurück. Ein unbekannter Ausgang oder Unwinding bestätigt keinen Abschluss.

Thread trägt den vorhandenen, nicht klonbaren JoinHandle durch die bestehenden Besitzer und Jobs. is_finished bleibt nur eine Bereitschaftsbeobachtung. Erst nach Rückkehr des tatsächlichen join wird der Beleg freigegeben, einschließlich möglicherweise noch laufender Thread-Destruktoren. Ein Workerfehler oder Panic bleibt im bestehenden Ergebnis erhalten; freigegebene Ressourcen bedeuten keinen erfolgreichen Lauf. Drop/Detach und verlorene Join-Erlaubnis werden nicht als Join gezählt. Erkannte Poisonierung bleibt unbestätigt.

Native Source- und Encoderkonstruktoren verwenden denselben Picker-Registry-Beleg. Die bisherigen Konstruktorwrapper ohne Prozessbeleg sind ausschließlich unter cfg(test) für bestehende synthetische Fixtures verfügbar. Die nicht sendbare Codec-Session entsteht weiterhin erst auf ihrem Encoderthread.

## Bestehende Joiner und Barrieren

Die getrennten Source-/Encoder-Joiner, ihre 64-Platz-Warteschlangen, Ergebnisveröffentlichung und Beibehaltung unzustellbarer Jobs bleiben erhalten. Lediglich der eindeutige Handle im Job wird um den Beleg ergänzt. Auf Main kommt kein Join hinzu. Ein blockierter Encoder-Destruktor verhindert dessen Join; der Source-Join kann über seinen getrennten Joiner weiter fertig werden.

CloseStatus verlangt workers_joined zusätzlich zu Picker-/Filterfreigabe, Pump-Ende, Raum-Attachment, tatsächlichem Raum-Join, Selection-Freigabe und dem weiterhin obligatorischen Nachweis anderer Besitzer. Die Modellphase beschreibt den Controller und ist keine globale Quit-Erlaubnis. Kein neuer Quit, Leerlauftimer oder normaler UI-Einstieg.

## Geprüfter Stand

277 ausgewählte Rustfälle bestanden, keine ignoriert: 212 Screen- und 65 Encoderfälle, 21 neue plus alle 256 bisherigen. 831 Unitfälle inventarisiert, keine volle Suite. Dreizehn neue Fälle prüfen reale Join-Erlaubnis, fertigen ungejointen Thread, blockierte Thread-Destruktoren, Fehler/Panic, verworfenen Handle, synthetischen Erzeugungsfehler, unbekannten Ausgang, Überlauf/Poisonierung und konkurrierendes Schließen. Fünf Source-/Encoderfälle verwenden vorhandene SDK-/Uhr-/Pool-Fixtures und beide tatsächlichen Joiner, einschließlich Source-Rückbau nach fehlgeschlagener Encoder-Vorbereitung hinter einem blockierten Join. Drei Kopflose-Slint-Fälle prüfen die kombinierte UI-Barriere. Null Fenstererzeugung; keine reale Apple-Quelle.

A1 friert 854 Eingaben ein und besteht alle drei Cargo-Befehle samt ganzem Wrapper. Tatsächliches neues Unitbinary (70928896 Bytes) lokal gesichert. Windows-Normalbuild fresh:true; bytegleich zum bereits erhaltenen tatsächlichen Binary, nicht gestartet. Warnungsüberschriften 12/12/3 unverändert. Neun Abschlussprüfungen sowie Dokumentformat/Indexpräfixe bestanden. Kein wiederholter oder breiterer Cargo-Lauf nach Erfolg.

Neun frühere Dateien geändert, vier neu, übrige 841 exakt. Frühere Testkörper bleiben bis auf zwei Moduldeklarationen erhalten. Vorbereitungs-/Medienzustände und Progress-/Drop-Körper bleiben bis auf beobachteten Spawn beziehungsweise Bereitschaftsweiterleitung erhalten. Die tatsächlichen Worker-Verarbeitungsschleifen, Capture, Session, SDK, Uhr, Farbe, SPS, Kern, Abhängigkeiten, ganzer Cargo.lock, Main und Slint bleiben unverändert. Geschützte Dateien und historische Fehler-/Binärstände erhalten; kein Android-Neubau.

Ein Vergleich im Abschlusshelfer erwartete überflüssige Closure-Klammern, die rustfmt entfernt hatte. Der alte Helfer, Fehlerwrapper und neun Diff-Logs sind erhalten. Nur der genaue reine Codec-Ausdruck wurde für diesen Vergleich normalisiert; vorhandene Logs wurden bytegleich geprüft und wiederverwendet. Keine Quellen-/Cargo-Änderung. Keine Rust-Compiler-, Laufzeit-, Patch- oder lokalen Lesefehler dieser Fortsetzung.

## Grenzen und nächste Arbeit

Der Beleg erfasst Versuchworker und bestätigt keinen Erfolg, Join permanenter Joiner-/SDK-Guard-Threads oder allgemeine Prozessruhe. Ein verlorener Job kann Abschluss dauerhaft verhindern; es gibt keinen Timeout-Ersatz. Native Factory-Wrapper sind noch nicht auf Apple kompiliert. Echte SDK-/ABI-/Link-/MainThread-/Picker-/SCK-/VT-/SPS-/Dekodier-/Farb-/Transportabnahme fehlen. Rust-Thread-/Mockprüfungen sind keine physische GUI-/CPU-/Thermikabnahme. Der OS-Erzeugungsfehler wurde nicht physisch provoziert; sein Fall ist eine Fixture ohne erzeugten Thread.

Die private Mac-Bildschirmquelle an den vorhandenen nativen Aufnahmevertrag anbinden. Zuerst video_source/video_worker und vorhandene Windows-/Android-/Mac-Kameraquellen lesen, dann einen schmalen Aufnahmeadapter mit ausdrücklichem Profil und Aufnahmefreigabe implementieren. Qualifizierte Ursprungsbilder und Zeit-/Farbbelege verwenden; verlustbehaftete Live-/Vorschaubilder nicht als vollständige Originalspur behandeln. Überlast und Unterbrechung müssen den vorhandenen Teilbestand und einen ehrlichen Fehler erhalten. Bestehende Capture-/Konverter-/Codec-/Aufnahme-/Join-Kette wiederverwenden, keine zweite Capture-Steuerung. Normale Mac-UI bis zur realen Abnahme gesperrt halten. Bei Antwort #264 zuerst das vorhandene Mac-Prüfskript und tatsächliche Fehler bearbeiten.

Fragen #261/#264, echte Ordner-/Pixel-Thermik, iOS, Mischsitzungen und übrige Parität bleiben offen. Normale Mac-UI, Vorschau und Originalbereitschaft bleiben gesperrt. Gesamtauftrag Todo, noch nicht abnahmereif.

Primärquelle: [Rust 1.99.1 JoinHandle](https://doc.rust-lang.org/std/thread/struct.JoinHandle.html). Lokale Belege: work/task155-macos-screen-joins-verification.json, build-results.json, research.json und source-snapshot-a1.json. Keine Anhänge.
