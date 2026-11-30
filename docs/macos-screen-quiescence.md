# macOS-Auswahl- und Filterfreigabe

Stand: TASK-0155, Fortsetzung 230. Der [private Slint-Adapter](macos-screen-ui.md) erhält einen konkreten Nachweis der vorhandenen Auswahl- und Filterbesitzer. Dieser Nachweis allein bestätigt noch keinen vollständigen Programmabschluss.

## Vorhandene Besitzer nutzen

Die bestehende Native-Capture-Struktur hält ihre Selection nach den SDK-Feldern. Selection hält wiederum die vorhandene Picker-Session samt Pending-Lease. Bei unbekanntem Abschluss hält der bestehende Retirement-Pfad diesen gesamten Besitzer. Deshalb kann dieselbe Registry auch eine Auswahl erkennen, die nach fehlgeschlagener Vorbereitung außerhalb des Controllers erhalten bleibt. Kein neuer SDK-Besitzersammler oder zweiter Capture-Lebenszyklus.

Ein bereits an Main übergebener, dort noch nicht freigegebener Filter kann jedoch länger leben als Pending. Registry.active allein war deshalb kein ausreichender Nachweis. Gate.delivery reserviert nun vor dem SDK-Retain einen Lieferbeleg. Reservierung und unwiderrufliches Schließen verwenden dieselbe Registry-Mutex; zwischen erfolgreicher Zulassung und Retain entsteht kein unbeobachteter Zwischenraum.

Die bestehende Main-Lieferung läuft in Delivery.run(body). Erst nach Ende des Bodys samt dessen lokalen/übernommenen Nutzlasten wird der Beleg vermindert. Wird ein geplanter Callback verworfen oder die Lieferung durch Unwinding abgebrochen, bleibt er offen. Die Reihenfolge der Zerstörung von Closure-Captures wird nicht als Freigabebeleg benutzt. Im normalen Erfolgsfall bleibt ein in die Auswahl übernommener Filter zusätzlich durch die bestehende Pending-Lease gedeckt.

## Abschluss beobachten

Retirement enthält ausschließlich Rust-Zustand derselben Registry. Beobachtererzeugung startet weder Quelle noch Auswahl und sperrt keine Zulassung. Erst ausdrückliches Schließen setzt die prozessweite, nicht erneut öffnende Zulassungssperre. Positiver Nachweis verlangt die Sperre, keine aktive Pending-Lease und null offene Lieferbelege. Erkannte Mutex-Poisonierung bleibt unbestätigt; sie wird nicht automatisch gelöscht oder als Freigabe interpretiert.

Platform, Controller und Pump reichen diesen selben Nachweis durch. Der private Native-Adapter verwendet dieselbe Singleton-Registry wie Picker.begin. request_close erhält zuerst die vorhandene Raum-Ausleihe; Busy schließt deshalb nicht heimlich die Picker-Zulassung. Anschließend werden Zulassung, Raum und Pump geschlossen. CloseStatus verlangt weiterhin alle bisherigen Barrieren und das obligatorische Prädikat anderer Besitzer. Kein neuer poll-, join-, hide- oder quit-Aufruf, kein zusätzlicher Leerlauftimer.

Die permanenten, begrenzten SDK-Beobachter bleiben bestehen. Sie sind geschlossen und dürfen keine neuen Filter behalten. Das ist kein Join sämtlicher SDK-Callbacks und kein Entladen des Frameworks. Ein verlorener Lieferbeleg kann den Abschluss dauerhaft offenhalten; es gibt keinen erfundenen Timeout-Abschluss.

## Tatsächliche Prüfung

256 ausgewählte Rustfälle bestanden, keine ignoriert: 191 Screen- und 65 Encoderfälle, 18 neue plus alle 238 bisherigen. 810 Unitfälle inventarisiert; keine volle Suite. Zwölf neue Rustfälle prüfen offene/geschlossene Zulassung, tatsächliche Pending-Freigabe, Nutzlast-Drop, verworfene beziehungsweise abgebrochene Lieferung, fremde Callbacks, Callback-Sturm, konkurrierendes Schließen, Poisonierung und threadübergreifende Beobachtung. Sechs Kopflose-Slint-Fälle prüfen Besitzer außerhalb des Controllers, wartende/verlorene Lieferungen, zurückgehaltene Auswahl nach Vorbereitungsfehler, einen zweiten Controller und Busy ohne implizites Sperren. Keine Fenstererzeugung, kein reales SDK.

A1 friert 850 Eingaben ein und besteht alle drei Cargo-Befehle samt ganzem Wrapper. Tatsächliches neues Unitbinary (70564864 Bytes) lokal gesichert. Windows-Normalbuild fresh:true; bytegleich zu einem bereits erhaltenen tatsächlichen Binary, nicht gestartet. Warnungsüberschriften 12/12/3 unverändert. Neun Abschlussprüfungen sowie Dokumentformat/Indexpräfixe bestanden. Danach kein wiederholter oder breiterer Cargo-Lauf.

Acht frühere Dateien geändert, drei neue, übrige 839 exakt. Die bisherigen Testassertionen bleiben erhalten; zwei Fixture-Weiterleitungen und eine Testmoduldeklaration sind ergänzt. Native Picker-SDK-Aufrufe und Besitzerfelder bleiben bis auf Lieferumfang und gemeinsamen Registry-Zugriff exakt. Tatsächlicher Capture-/Source-/Session-/Worker-/Uhr-/Farb-/SPS-/Kerncode, Abhängigkeiten, ganzer Cargo.lock, Main und Slint bleiben unverändert. Geschützte Dateien und alle historischen Fehler-/Binärstände erhalten; kein Android-Neubau.

Ein JavaScript-Syntaxfehler im Abschlusshelfer trat vor dessen Prüfungen/Schreibvorgängen auf. Fehlerwrapper und alter Helferstand sind erhalten; nur der Helfer wurde repariert und erneut ausgeführt. Keine Rust-Compiler-, Laufzeit-, Patch- oder lokalen Lesefehler dieser Fortsetzung. Eingefrorene Quellen und tatsächliche Buildausgaben blieben unverändert.

## Verbleibende Nachweise

Rustworker aus abgebrochener Vorbereitung können nach Freigabe der nativen Selection noch bei den vorhandenen Joinern liegen. Der neue Picker-/Filterbeleg bestätigt deren Join nicht. Das externe Besitzerprädikat bleibt deshalb erforderlich. Der Modellstatus beschreibt weiterhin den Controller; nur der kombinierte CloseStatus kann die Abschlussbarrieren bewerten.

Die vorhandenen getrennten Source-/Encoder-Joiner bei abgebrochener Vorbereitung beobachten und tatsächliche Rust-Joins in den Abschlussnachweis aufnehmen. Vorhandene Jobs, Kontrollzustände und Worker wiederverwenden; keine neue Capture-/Retirement-Steuerung. Ein gesendeter Job, ein fertiger Worker oder Drop ohne Join genügt nicht. Verworfene/unklare Jobs dürfen keinen vollständigen Abschluss vortäuschen. Das übrige externe Besitzerprädikat bleibt erforderlich. Normale Mac-UI gesperrt halten; bei Antwort #264 zuerst das vorhandene Mac-Prüfskript und tatsächliche Buildfehler bearbeiten.

Reale Mac-Kompilierung und SDK-/ABI-/Link-/MainThread-/Picker-/SCK-/VT-/SPS-/Dekodier-/Farb-/Transportabnahme bleiben offen. Die Native-Makroänderung wurde unter ENVY nicht als Apple-Code kompiliert. Fragen #261/#264, echte Ordner-/Pixel-Thermik, iOS, Mischsitzungen und übrige Parität sind weiter offen. Normale Mac-UI, Vorschau und Originalbereitschaft bleiben gesperrt; Gesamtauftrag Todo und noch nicht abnahmereif.

Primärquellen: [Rust-Destruktoren](https://doc.rust-lang.org/reference/destructors.html), [Mutex-Dokumentation für Rust 1.99.1](https://doc.rust-lang.org/std/sync/struct.Mutex.html). Lokale Belege: work/task155-macos-screen-quiescence-verification.json, build-results.json, research.json und source-snapshot-a1.json. Keine Anhänge.
