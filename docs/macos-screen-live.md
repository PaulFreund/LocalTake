# Privater macOS-Screen-Livebesitzer

Formatgrenzen aktualisiert in TASK-0155 /375: SDR bis3840×2160, gleiche
Uhr-/Farb-/Freigabe- und Abschlussverträge. Die nachfolgenden früheren
Prüfberichte behalten ihre Herkunft; aktueller Build-/Testnachweis siehe
[Paritätsstand](native-parity.md). Geliehene SDK-Puffer sind einschließlich
Zeilenpadding auf35.389.440 Bytes begrenzt, eigene Kopien bleiben eng gepackt.


Stand: TASK-0155, Fortsetzung 225. Ein privater Sink führt die geprüften Bilder der [Source](macos-screen-source.md) über begrenzte Kopien zum [Screen-Codec](macos-screen-codec.md) und vorhandenen Rust-Live-Kern. Die gemeinsame Hauptthread-Steuerung und normale UI sind noch nicht angebunden. Es wurde keine reale Quelle, Raumverbindung oder Apple-API gestartet.

## Qualifizierte Kopien

Input implementiert den vorhandenen Source-Sink. Es übernimmt ausschließlich ein geliehenes LiveFrame und dessen qualifizierte Präsentationszeit. Die drei vorab erzeugten NV12-Puffer werden wiederverwendet; höchstens 37.324.800 Bytes Bilddaten bei 3840×2160, zusätzlich zu den getrennten Source-/SDK-/Protokollpuffern. Es gibt keine Warteschlange unbeschränkter Kopien und keine neue Skalierung oder Farbumwandlung. Die ausdrücklich übergebenen Settings werden genau verwendet, ohne heimliche Qualitätsänderung.

Eine Kopie enthält dieselben vollständigen Quellmetadaten, rohe Dauer/displayTime, Sequenz, Uhrintervall und schwache Quellidentität. Der schwache Verweis hält keine BGRA-Poolpixel. Beliebige Bytes oder Zeit-/Farb-Tags können keinen qualifizierten LiveCopy erzeugen; bis zum tatsächlichen Kopieren und nach clear ist sein Nutzdatenzugang gesperrt. BT.709/Center bleibt bis zum bereits strengen Codec erhalten.

Die Eingabe prüft genaue Settings, Intervallmitte und Frische des ganzen Intervalls vor/nach der Kopie. Nachfolgende angenommene Bilder müssen von derselben Quelle stammen und Sequenz sowie beide Zeitgrenzen erhöhen. Die Produzentenseite verwendet eine kurze Datenmutex, damit ein erstes statisches Bild nicht schon an einer Zustandsabfrage des Workers verloren geht. Sie kopiert darunter begrenzt; kurze Mutex-Konkurrenz ist möglich. Dort laufen weder SDK noch externe Callbacks oder Kapazitätswarten. Bei Druck wird ein Bild ausgelassen oder der letzte wartende Puffer ersetzt; entsprechende Zähler sind keine vollständige Verlustmessung der Quelle.

## Eigener Encoderthread

Nur eine reine Rust-Fabrik geht an den neuen Thread. Dort entstehen Codec und nicht sendbare Session; dort laufen Probe, Reset, Encode, Finish und tatsächliche Zerstörung. Der reale private Mac-Einstieg verwendet den bestehenden VideoToolbox-Screen-Codec mit unveränderter Hardware-, NV12-, Metadaten- und SPS-Prüfung. Die bestehende Kamera-Views-Schnittstelle würde Chroma verlieren und Screen-Ankunftszeiten einsetzen; sie wird für diesen Übergang nicht verwendet. Capture/Selection bleiben beim getrennten Hauptthread-Besitzer.

Der vorhandene Live-Kern prüft weiterhin ausdrücklich aktivierte Screen-Freigabe, deren Revision sowie die konkrete Publisher-ID. Stop verwendet die quellgebundene ID. Fehler bleiben im Progress dieses Besitzers: ein bloßer revisionbezogener Video.failed-Aufruf könnte sonst einen neueren Publisher derselben Freigaberevision löschen. Alte Input-Kopien dürfen nach Abschluss keine Ersatzquelle löschen oder den gespeicherten Abschluss verändern.

Nach jeder Paketübergabe wird eine beobachtete Fehlerzurückweisung des Kerns als Bitstream-Fehler weitergegeben, bevor Erfolg gezählt wird. Seine Grenzen bleiben unverändert: 1 MiB und 128 NALs je Live-Bild sowie Constrained Baseline bis Level 3.1. Der Codec hat weitere Annahmegrenzen, die keine automatische Live-Unterstützung bedeuten. Tatsächliche Mac-Ausgabe muss außerdem alle Farb-/Center-/SPS-/Zeitverträge erfüllen; unpassende Ausgabe wird abgewiesen. Keine Bitumschreibung, kein Aufweichen des Kerns.

## Ausdrückliche Live-Zeitregel

Ein Captured-Bild beginnt am Mittelpunkt seines qualifizierten Capture-Intervalls. Für die Dauer wird zunächst bis zum nächsten Bild oder etwa 100 ms Lookahead gewartet. Danach folgen bei statischem Inhalt Held-Präsentationen im 500-ms-Raster. Diese tragen weiterhin dieselben rohen Capture-Metadaten und dieselbe Quellsequenz. Neue Capture-Dauer oder Quellsamples werden daraus nicht erfunden. Bilder, die hinter der bereits fortgeschrittenen Live-Präsentation liegen, können ausgelassen werden.

Mehr als eine Sekunde Rückstand erzeugt einen neuen Codec-/Publisher-Epoch: der alte Publisher wird zuerst geschlossen, der tatsächliche Codec wird auf seinem Thread beendet und zerstört, erst danach entsteht ein neuer. Der Live-Haltezeitpunkt wird ausdrücklich neu angesetzt; rohe Capture-Zeit bleibt erhalten. Es gibt kein unbegrenztes Nachholen. Eine erneute lange Initialisierung ohne irgendeine Ausgabe endet nach einer solchen Neuerzeugung mit Timeout, statt fortlaufend SDK-Sessions anzulegen. Scheduling und SDK können Fristen überschreiten; das ist keine harte Latenzgarantie.

Die flüchtige letzte Live-Leihe wird beim Schließen verworfen. Diese Anzeige-Regel ersetzt weder eine dauerhafte Originalspur noch einen Originalverlustvertrag, Hintergrundaufnahme oder physische Uhrabnahme. Stats zählen Codec-/Kern-Übergaben, keine Peer-Quittungen und nicht jede tatsächliche Ringpufferkopie. Bestehender Kerndruck kann Bilder auslassen und auf ein späteres IDR warten. Besitzer-Progress, Raumzustand und tatsächlicher SCK-Zustand bleiben getrennt.

## Tatsächlicher Abschluss

Die reale Join-Berechtigung bleibt erhalten. progress übergibt fertig erscheinende Handles, Drop auch noch laufende Handles, an einen eigenen begrenzten Prozess-Joiner. Main/Source-Aufrufer führen keinen Join aus. Erst dessen wirklicher Join nach Codec-/Thread-Zerstörung setzt Ended. Produktionsbudget: 64 Livebesitzer-Versuche im Prozess; Joinqueue: 64. Bei unerwartet voller/unterbrochener Queue wird der genaue Job behalten und Retained gemeldet. Der Prozess-Joiner selbst lebt absichtlich bis zum Programmende.

Ein blockierter SDK-Aufruf, Destruktor oder Threadabschluss kann diesen Joiner und spätere Jobs verzögern. Er bestätigt keinen fingierten Abschluss. Der bestehende Source-Joiner bleibt getrennt. Damit liegen auch die Source-Endbedingungen weiter separat vor: SDK-Owner-/Selection-Freigabe und Source-Worker-Join. Die nächste private Hauptthread-Steuerung muss beide Besitzer überwachen, bei asynchronem Encoderfehler Capture stoppen und main-progress weiterführen. Erst beide tatsächlichen Abschlüsse dürfen einen Gesamtabschluss ergeben. Ein normaler UI-Start erfolgt hier nicht.

## Tatsächliche Prüfung und erhaltene Stände

A4 besteht 175 ausgewählte Rustfälle ohne ignorierte Fälle: 110 bisherige Screen- und 65 Encoderfälle, insgesamt 23 neue und 152 bisherige. 729 Unitfälle wurden inventarisiert; keine volle Suite. Die neuen Fälle verwenden den echten Konverter, eine unabhängig geschriebene synthetische SPS, einen nicht sendbaren Rc-Sessionbesitzer auf einem echten Rust-Thread und den in-memory Live-Kern ohne Peertransport. Access Units bleiben Struktur-Stubs und kein dekodierter Hardware-Ausgang.

Geprüft werden exakte Kopien/Metadaten, gesperrte unbefüllte Kopien, Quellidentität/Sequenz/Frische/Settings, der konkrete Sink, statische Haltebilder, Pufferersetzung bei blockiertem Encode, Live-Zeit-/Lückengrenzen, tatsächliche Neuerzeugung nach Stillstand, begrenzte wiederholt langsame Initialisierung, Consent-Pause/Resume, veralteter Input gegenüber Ersatzpublisher, Fehler bei Konstruktion/Probe/Encode/Finish, frühere Fehler vor späterem Drop-Panic und tatsächliche Zerstörung/Join außerhalb des Aufrufers. Ein codecgültiges Paket über dem Live-Budget muss den Besitzer beenden und darf keinen Erfolg erhöhen.

A1 kompilierte, bestand 110 Screen- und 53 Encoderfälle und scheiterte in zehn neuen Fällen an nicht passenden synthetischen Baseline-Flags. Die echte Kernprüfung verlangte bereits das Kompatibilitätsbit 0x40. Vor Änderungen wurden Wrapper-Ende, tatsächliches Unitbinary, Quellen und Logs gesichert; Normalbuild nicht erreicht. A2 korrigierte ausschließlich diese neuen Testfixtures und bestand 173 Fälle sowie Normalbuild. Auch dieser tatsächliche erfolgreiche Stand wurde gesichert. Die Abschlussprüfung fand danach die unterschiedlichen Paketbudgets; A3 ergänzt Fehlerweitergabe und den unabhängigen Budgetfall, der besteht. Ein anderer asynchroner Fall überschreitet dort seine Testfrist; einzeln besteht er auf dem erhaltenen Binary. Die Prüfung findet die erste statische Kopie, die unter try_lock-Konkurrenz verschwinden konnte. Nach Sicherung des ganzen A3-Wrappers und Binaries ersetzt A4 diese Zulassung durch die kurze Datenmutex und prüft den ersten statischen Frame bei absichtlich gehaltener Zustandsmutex. SDK-/IO-/Kapazitätswarten bleibt ausgeschlossen; die Sink-Dokumentation nennt kurze Datenkonkurrenz ausdrücklich.

A1/A2/A3/A4 frieren jeweils 837 Eingaben ein. Endstand: sieben frühere Dateien geändert, sechs ergänzt, übrige 824 exakt erhalten; die ersten drei Stände hatten sechs frühere Änderungen und 825 unveränderte Eingaben. Vorherige Testfunktionen bleiben erhalten. Zehn Cargo-Befehle insgesamt, acht erfolgreich und zwei fehlgeschlagene Testbefehle; keine Compiler- oder Hilfsskriptausführungsfehler. Elf frühere Laufzeitfehler bleiben dokumentiert, im Endstand keine. Eine atomare Research-Patchvorbereitung scheiterte ohne Änderung und wurde korrigiert; eine frühe optionale Logabfrage fehlte. Finale Warnungsüberschriften 12/12/3 unverändert. Windows-Normalbuild erfolgreich, bytegleiches erhaltenes tatsächliches Binary aus Fortsetzung 224, fresh:true, nicht gestartet. Android wurde nicht neu gebaut; tatsächlicher früherer ARM-Stand erhalten.

Native Apple-SDK-/Rust-/ABI-/Link- und reale VT-/SPS-/Dekodier-/Screen-/Transportabnahme fehlen. Bei Antwort auf #264 zuerst sh scripts/native-macos-devices-check.sh auf dem bestehenden bereitgestellten Mac, dann echte Fehler und synthetische Encoder-/Farbnachweise bearbeiten. #261 zum echten Ordner-/Pixel-/Thermiknachweis bleibt ebenfalls offen. Gesamtauftrag Todo, nicht abnahmereif; nächste unabhängige Arbeit ist die private gemeinsame Hauptthread-Steuerung.

Primärquellen: [JoinHandle](https://doc.rust-lang.org/std/thread/struct.JoinHandle.html), [SyncSender](https://doc.rust-lang.org/std/sync/mpsc/struct.SyncSender.html), [Condvar](https://doc.rust-lang.org/std/sync/struct.Condvar.html). Lokale Belege: work/task155-macos-screen-live-verification.json, build-results.json, research.json und source-snapshot-a1/a2/a3/a4.json. Keine Anhänge oder Veröffentlichung.
