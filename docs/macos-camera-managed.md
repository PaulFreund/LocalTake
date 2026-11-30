# Private verwaltete Mac-Kamera — TASK-0155, turn 218

Die vorhandenen Aufnahmebesitzer können jetzt ausdrücklich den privaten Mac-Kamera-Originalpfad wählen. Der Gesamtauftrag bleibt Todo und ist nicht abnahmereif. Ein echter Mac-/Apple-SDK-/Kamera-/VideoToolbox-Nachweis fehlt; normale Kamera-Factory, Auswahl und UI bleiben gesperrt.

## Verhalten

`media_recorder::Spec::MacCamera` wird zu `media_take::TrackSpec::MacCamera`. Metadaten und der markierte Video-Worker gehören zur selben vorbereiteten Aufnahme wie Source/Control; Token, Ursprung und Format müssen passen. Die private Mac-Konstruktion hält die genaue UID in der Quellenfactory. Sie aktiviert keinen Sensor zwischen Takes und ersetzt keine normale Geräteauswahl. Quellenkennungen werden nicht als neue Spurmetadaten eingeführt; Auswahlbeschriftungen bleiben im vorhandenen generischen Beschriftungspfad.

Vorbereiten und ausdrücklicher Start bleiben getrennt. Originalmaske sowie vorhandene freiwillige Vorschau-/Livetaps nutzen ihre bisherigen Grenzen. Beim Abschluss erhalten zuerst alle Quellen den Stop, dann werden die tatsächlichen Quellenbesitzer verbunden. Erst danach folgen Worker und gemeinsamer Finalizer. Ein abgebrochenes asynchrones `finish()` behält diese Besitzer und veröffentlicht keinen vorzeitigen Abschluss. Während eines gehaltenen Quellenjoins bleibt produktiver Export mit Busy gesperrt.

Die neue schmale Codec-Weiterleitung ruft dieselben Plattformimplementierungen mit denselben Einstellungen auf. Android kompiliert die Anwendung unter `client`; der relative Import funktioniert dort ebenso wie im Desktop-Binary. Nur Unit-Tests können ausdrücklich einen synthetischen Codec am Kameraspurentwurf übergeben. Er verzögert ein Bild bis zum nächsten Push beziehungsweise Finish. Er produziert Container-Testbytes, keine decodierbaren Kamerabilder. Es gibt keine Auswahl dieses Stubs anhand von Beschriftungen oder Umgebungsvariablen.

Der bisherige Originalvertrag bleibt erhalten: drei vorab angelegte NV12-Bilder, geordnete Übergabe ohne Ersatzbilder, terminaler gemeldeter SDK-/Pufferverlust, bestätigtes BT.709 im Videobereich mit BT.709-Transfer, rationale PTS und tatsächliche SDK-Dauer. Uhranker, Rate, lokale Nanosekundengrenzen und Folge bleiben als SEI je AVC-Zugriffseinheit erhalten. Die Mikrosekundenprojektion und letzte SDK-Dauer ersetzen diese Rohfakten nicht. Die ursprünglichen Speicher- und Warteschlangenbudgets sind unverändert.

## Prüfung

| Gruppe              | Bestanden | Vorhandene ignorierte Fälle |
| ------------------- | --------: | --------------------------: |
| media_recorder      |        21 |                           2 |
| video_source::macos |        71 |                           0 |
| video_worker        |        23 |                           1 |
| media_take          |         6 |                           0 |
| source_choices      |         8 |                           5 |
| Gesamt              |       129 |                           8 |

Neun neue und 120 erhaltene Fälle; 580 Fälle im Unitbinary, nur diese Gruppen ausgeführt. Die acht ignorierten Fälle verlangen eigene freigegebene Screen-/Fenster-/Prozess-/gemischte Runner oder eine ausdrücklich gelieferte eigene Replaydatei. Sie wurden nicht aktiviert.

Die neuen Fälle prüfen vollständige Aufnahme, SDK-Verlust, Push- und Finishfehler, abgebrochenes Finish mit gehaltenem tatsächlichem Join, Drop vor Start, fremden Take, ausdrücklich ausgewiesene Originalmaske und Abweisung unmarkierter Videometadaten. Sechs Fälle verfolgen den tatsächlichen gemeinsamen Besitzer-, Worker-, Mux-, Speicher- und Finalizerpfad bis zu gespeichertem AVC, produktivem Export und erneutem Öffnen desselben Archivs. Zugriffseinheiten und rationale Herkunftsfakten bleiben bytegleich; Fehlerbestände bleiben unvollständig. Das ist kein Sensor-, nativer Codec-, UI-, Koordinator- oder gemischter Sitzungsnachweis.

Die synthetische Bildeinspeisung serialisiert ihren Poolzugriff gegen Verwaltungszugriffe. Sie benutzt den exakt erhaltenen produktiven Körper nach der Sperrenübernahme. Reale SDK-Callbacks verwenden weiterhin try_lock und den bisherigen Verlustvertrag; alle früheren Pool-/Druck-/Zeit-/Stopassertionen sind unverändert. Daraus folgt kein Durchsatz-, Latenz- oder Wärmenachweis.

## Fehlerstände und Builds

A1 kompilierte, aber acht neue Fixturefälle scheiterten: falsche Annahmen zu erneutem Öffnen mit gehaltener Archivreferenz, exklusiven Capture-Leases und dem vom MP4-Writer reservierten wide-Block sowie ein tatsächlicher Callback-Mutexverlust. Das fehlgeschlagene Binary, die Logs und 807 eingefrorene Eingaben wurden vor der Korrektur erhalten. A2 korrigiert die Fixtureannahmen; kein alter Test wurde abgeschwächt. Danach bestanden alle 129 Fälle und der Windows-Build.

Der notwendige ARM64-Check fand anschließend E0432 im neuen Import. Nach Sicherung des fehlgeschlagenen Stands und der wirklichen bisherigen Bibliothek ändert A3 nur diese Importzeile; die übrigen 806 Eingaben und alle Tests bleiben unverändert. Erneut bestanden 129 Fälle und der normale Windows-Build, danach die ARM64-Bibliothek. Beide finalen Builds sind neu kompiliert und erhalten, nicht gestartet oder installiert. Kein APK, Paket, Signieren oder SDK-/Geräterefresh.

Insgesamt 15 Cargo-Befehle: 13 erfolgreich, zwei fehlgeschlagen; ein Compilerfehler und acht fehlgeschlagene A1-Testfälle. Zusätzlich wurden zwei verfrühte Wrapperstarts vor Cargo und eine atomar abgewiesene Patchvorbereitung festgehalten. Finale Warnungen entsprechen den vorhandenen Warnungen: zwölf pro Unitgruppe, drei im Windows-Normalbuild; ARM64 19 Anwendungs-, eine Abhängigkeits- und eine Buildwerkzeugwarnung. Kein MSRV-1.92-Lauf.

Sieben frühere Eingaben geändert, drei hinzugefügt, übrige 797 erhalten. Native Encoderimplementierungen, Web/Kern, UI, Java/JNI, Audiopfad, Abhängigkeiten, Features, ganze Lockdatei und geschützte Dateien bleiben erhalten. Der Mac-Prüfweg `sh scripts/native-macos-devices-check.sh` führt nun auch die neuen Recorderfälle aus; hier wurde nur seine Shellsyntax geprüft.

## Offene Abnahme und Fortsetzung

SDK-Aufrufe können weiterhin blockieren. Unbekannte native Stilllegung hält Registrierung und Autorität; es wird kein endlicher Join versprochen. Die Uhrgrenzen sind keine physisch bestätigte Kameragenauigkeit. Frühe SDK-Callbacks, Farb-/Format-/Gerätewechsel, echter Codec und die vollständige Mac-Lebensdauer müssen auf einem vorhandenen Mac geprüft werden.

Fragen #261 und #264 bleiben offen; keine doppelte Frage oder Main-Nachricht. Bei Mac-Zugang zuerst das genannte Prüfshellskript und echte SDK-/Rust-/Linkfehler bearbeiten. Ohne Antwort folgt weitere native Parität: den bisher fehlenden privaten Mac-Bildschirmadapter nach Prüfung aktueller offizieller API-/Mindestversions- und Auswahlverträge beginnen. Normale Factory/UI bleiben bis zur jeweiligen echten Abnahme gesperrt. Keine Anhänge.

Lokaler Bericht: `work/task155-macos-camera-managed-verification.json`. Die vorherigen [Originalgrenzen](macos-camera-original.md) bleiben gültig.
