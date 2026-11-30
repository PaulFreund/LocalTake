# Liveaudio: Bereitschaft vor dem Eingangsstart

TASK-0155, 06.11.2026, Fortsetzung von `android-live-phases.md`.

## Umsetzung

Der Live-Worker zwischen Takes baut seinen leeren FIR-Filter und unbenutzten
Opus-Encoder auf dem eigenen Thread auf. Erst nach einer einmaligen
Bereitschaftsrückmeldung gibt die Raumsteuerung `start_live` frei. Der
geöffnete AAudio-Stream bleibt bis dahin ungestartet. Weder PCM-Priming noch
Quelle, Pakete, Datei oder Originalwriter entstehen durch die Vorbereitung.
Der erste tatsächliche Block setzt die Filterposition auf seine reale
Sampleposition; kein Nullpadding oder synthetischer zeitlicher Vorsprung.

Das Bereitschaftsereignis wird im vorhandenen Raumloop zusammen mit
Quellenzustand, Pause, Vorbereitung eines Takes und Shutdown verarbeitet.
Kein Warten auf einen Konstruktor innerhalb dieses Controllers. Beobachter
und vorbereitete Ressourcen sind an die konkrete Freigabegeneration gebunden;
nach dem Warten wird sie erneut geprüft. Stop wird vor und zwischen den
beiden Konstruktoren sowie nach der Codecerzeugung geprüft. Ein einzelner
nativer Konstruktor wird nicht gewaltsam unterbrochen. Schließen signalisiert
beide Kinder und wartet weiterhin auf deren tatsächliche Rückkehr; der
Bereitschaftsbescheid ersetzt keinen Join. Veralteter Fehler darf eine neue
Freigabe nicht fehlschlagen lassen. Kein automatischer Wiederholungsversuch.

Der Live-Beobachter einer laufenden Originalaufnahme verwendet weiterhin den
bisherigen Startweg. Die Originalpersistenz und deren Fehlergrenzen sind von
dieser Vorbereitung unabhängig. Qualität, Floatreihenfolge, Koeffizienten,
Codecprofil, Samplezeit, Pacing, acht Mailboxplätze/4.096 Frames, 200-ms-Ablauf,
XRun-/Zeitprüfung und Originalsamples/-format bleiben erhalten. Vorbereitete
Ressourcen werden nur einmal verwendet; spätere Lücken starten die bestehende
Filter-/Encoderverarbeitung weiterhin neu.

Android-Debug erfasst zusätzlich das Alter der `Prepared`-Veröffentlichung
beim Eintritt in den Raumhandler, dessen Vorarbeit, Worker-Erzeugung,
Vorbereitung und anschließende Bindung. Das Alter ist keine reine
Scheduler- oder CPU-Zeit: es enthält die Zeit bis zu diesem Eintritt,
einschließlich anderer Aufgabenausführung und möglicher Nativebridge-Arbeit.
Maximale Worker-Aufrufkosten erhalten ihren Aufrufindex; die größte
Opus-Kostenstelle außerdem Encoder-Epoche und Aufruf innerhalb dieser Epoche.
Feste Zahlenaggregate, keine Medien-/Geräte-/Raum-/Peerkennungen oder Ausgabe
je Block/Paket. Die bisherigen 15 Eingangsmarken bleiben verfügbar.

## Automatische Prüfungen und Paket

166 Clientprüfungen einschließlich ausdrücklich aktivierter endlicher
Vergleichsprobe bestanden. Drei neue Prüfungen vergleichen vorbereiteten und
frisch erzeugten Filter/Codec bitgenau bei 8/44,1/48/96/192 kHz und Null-/
Langzeitpositionen, prüfen das Entfernen eines alten Filterrests sowie
ausstehende Bereitschaft, Entzug/Generationswechsel, Vorbereitung eines Takes,
gehaltene Worker-Rückkehr und veralteten Vorbereitungsfehler. Bestehende
Lebensdauer-/Fehler-/Original-/Queueprüfungen bleiben erfolgreich.

Die Windowsprüfung kompiliert den neuen Android-Diagnosezweig nicht. Der
erste Androidbuild fand dort `Duration` ohne Typimport. Vollqualifizierter
Rückgabetyp korrigiert, abschließender Formatcheck und neuer Androidbuild
bestanden. Seit den bestandenen 166 Hostprüfungen änderte sich ausschließlich
diese auf Windows ausgeschlossene Typqualifikation. Fehlgeschlagener Build,
erster Quellenstand und finaler Stand separat erhalten; keine bestandene
Androidabnahme aus dem Hostlauf abgeleitet.

Finales APK SHA-256
`bb8d67a3213a7bc31bf4c09bebd23aa574364927de8e77c47d43bc135cae6b82`,
mit bestehendem Schlüssel gebaut/signiert. Unabhängige ZIP-/CRC-/ARM64-/
16-KiB-/Activity-/Bibliotheksprüfung bestanden. 631 Compilerbelege: Client/
Kern und übrige Pakete opt0, SHA2 opt3, Debug-/Overflowprüfungen aktiv,
Original-Profiler aus. Fünf andere Paketnutzdaten einschließlich Dex sind
bytegleich zum vorigen APK `042a55fa`. Keine neue Abhängigkeit oder Lockänderung.

## Tatsächlicher Androidlauf

Eigener API-36-x86_64-AVD, ARM64-Debug über Nativebridge, zwei CPUs/2 GiB,
WHPX/SwiftShader, Hostaudio und Kameras aus. Privater lokaler Vue-/Edge-
Empfänger 156.0.4314.58 ohne eigene Quellen und externe ICE-Dienste. Neues
isoliertes Room-/Archivziel. OS-Recht, sichtbares internes Mikrofon und
Livefreigabe einzeln ausdrücklich bedient; SDK-Route im Lauf geprüft.

Der Kaltlauf bestätigt die Reihenfolge: Vorbereitung 51,504 ms Filter und
21,079 ms Codec endet vor dem Startauftrag. Schon vor dem Raumhandler liegen
2.625,320 ms seit `Prepared`, danach Vorarbeit 2,992 ms und Worker-Erzeugung
7,546 ms. `prepared`-Rückkehr bis Startauftrag insgesamt 2.915,550 ms;
Zeitanteile auf unterschiedlichen Threads können überlappen.

Der Kaltlauf ist weiterhin lückenhaft: 68 Capture-Mailboxüberläufe und
94.208 fehlende Eingangsframes. Erster Opus-Aufruf 162,270 ms, Maximum
1.097,574 ms bei globalem Aufruf 2, erster Aufruf der zweiten Encoder-Epoche.
Der erste Filteraufruf einschließlich Opus dauert 230,490 ms; auch nach
Vorbereitung kann das begrenzte Livepostfach überlaufen. Keine allgemeine
Kaltstartbehebung oder Gesamtbeschleunigung gegenüber früheren Läufen
behauptet. Die funktionale Verbesserung ist die geprüfte Bereitschaft und
Fehlerbehandlung vor dem Start des Eingangs, ohne versteckte Audiosamples.

| Messung | Kalt | Warm 1 | Warm 2 |
| --- | ---: | ---: | ---: |
| Alter von Prepared beim Handlereintritt, ms | 2.625,320 | 1,460 | 1,471 |
| Vorarbeit im Handler, ms | 2,992 | 4,098 | 0,079 |
| Worker-Erzeugung, ms | 7,546 | 17,978 | 2,084 |
| Filter vor Capture, ms | 51,504 | 2,090 | 4,902 |
| Codec vor Capture, ms | 21,079 | 1,124 | 5,780 |
| opened-Marke bis requesting, ms | 2.931,747 | 64,976 | 29,443 |
| Erster Opus-Aufruf, ms | 162,270 | 2,667 | 11,629 |
| Größter Opus-Aufruf, ms | 1.097,574 | 24,551 | 42,959 |
| Globaler Index dieses Maximums | 2 | 17 | 721 |
| Epoche / Aufruf darin | 2 / 1 | 1 / 17 | 1 / 721 |
| Neue Filter-/Codecaufbauten nach Capture | 3 / 3 | 0 / 0 | 0 / 0 |
| Neue Mailboxüberläufe | 68 | 0 | 0 |
| Neue Eingangslücken, Frames | 94.208 | 0 | 0 |
| Neue Subscriberübersprünge | 109 | 0 | 0 |
| Neue Opus-Busy-Ereignisse | 1 | 1 | 0 |

Alle sechs Probe-/Eingangsstreams schließen auf ihrem Besitzerthread, die
drei gestarteten Eingänge erhalten vorher Stop. Angeforderte und aktive
Route 8 stimmen. Laufzeiten bis zur ausdrücklichen Pause 41,384 / 55,302 /
53,179 s, wegen manueller Bedienung unterschiedlich; kein gleich langer
Benchmark. Kein AAudio-XRun oder natürlicher Paketzeitfehler in diesen Läufen.
Frühere natürliche Zeitfehler und die Originalqueue-Ausfälle bleiben offen.

Gemeinsame Paket-/Decode-Momentaufnahmen 52 / 305 / 305: 662 Pakete /
635.520 endliche Mono-/48-kHz-Samples, jeweils 960 Samples. Kalter Präfix
79 fehlende 20-ms-RTP-Positionen, warme Ausschnitte durchgängig; alle
Intervalle auf dem 960-Sample-Raster. Netzverlust null schließt Verluste vor
dem Netz nicht aus. Insbesondere wird trotz durchgängiger warmer Ausschnitte
kein allgemein verlustfreier Warmlauf behauptet: auch Warm 1 meldet ein
neues Opus-Busy-Ereignis. RTP-Wakeup-Maximum im Raum 356.670 µs. Letzte Pause
41,118 s unverändert 7.071 Netzpakete / 855.831 Byte, PLC steigt ohne neue
Pakete. Trennen entfernt den Peer. Keine Rohmedien gespeichert.

Die Vorbereitungszeilen liegen in allen drei Läufen vor dem jeweiligen
`AAudioStream_requestStart`; Filter und Codec wurden dabei auf dem späteren
Live-Workerthread erzeugt. Vorbereitungszeilen 96–98 Byte, Pending-Zeilen
127–132 Byte, Bindungszeilen 87–89 Byte, Kostenzeilen 631–684 Byte, jeweils
mit Logcatpräfix. Die Zusatzfelder sind fest begrenzt. Abbruch-/Fehlerverhalten
ist synthetisch geprüft; ein tatsächlicher Android-Abbruch mitten in der
Vorbereitung wurde nicht absichtlich provoziert.

## Zusatzprüfung: Live ohne Originalablage

Nach normalem Trennen des ersten Links wurde die Ablage ausdrücklich
ausgeschaltet. Persistierte Ordnerwahl ist `null`, sichtbare Mikrofonwahl und
gesetzte Livefreigabe bleiben bestehen. Derselbe neue Zugang Alive9 wird
unter dem unverändert laufenden Koordinator erneut geöffnet; kein alter
privater Raum unter einem neuen Schlüssel. Eigener Webpeer mit RTC- und
Datenkanälen verbunden, aber keine Eingangstracks und null Opus-Pakete.
Die 30-s-Sammlung erreicht ihr Minimum nicht. Spätere Statusaufnahme bestätigt
weiter null Frames; Liveanzeige ausgeschaltet und Fortsetzen deaktiviert.
Keine neue AAudio-Öffnung, kein Writer/Take, kein neues Original.

Der Code bestätigt die Kopplung: `session.rs` erzeugt den Recorder über
`factory.zip(archive.clone())`; `recording::Scope` erfordert ein
`Arc<Archive>`. Damit wird ohne Originalablage auch die darin laufende
Livesteuerung nicht erzeugt. Das ist ein bestätigter fehlender Betriebsmodus,
kein Audio-/IME-/Netzgerätefehler und kein erfolgreicher Live-nachweis.
Dieser Befund benötigt eine gezielte Trennung von Live-Steuerung und optionaler
Originalablage; keine versteckte Ersatzablage oder erfundene Originalfähigkeit.
Originalvorbereitung muss ohne tatsächliches Archiv weiterhin klar scheitern,
während Freigabegeneration, Dateirechte, Leases und echte Besitzerjoins gelten.

## Erhaltung und Fortsetzung

Alle 13 bisherigen Raumdateien und 671 Archivdateien einschließlich altem
unbestätigtem Rest bytegleich. Ein neuer Raumzugang erhalten, insgesamt 14.
Neuer Testarchivordner enthält nur `archive.lock`. Quellen-/Livewahl per
erneuter Geräteabfrage gesperrt, Ablage bleibt aus, Mikrofonrecht/Testflags
zurückgesetzt, ursprüngliche IMEs exakt wiederhergestellt, Test-IME und
Weiterleitung entfernt. Beide Raumlinks normal getrennt. Produkt/Web/Vite/
Koordinator/Emulator/ADB beendet; letzte Prozess-/Portprüfung leer, fremde
Prozesse unberührt. Keine Quell-/Aufnahme-/Belegdatei gelöscht, verschoben
oder komprimiert. Bekannter System-UI-Boot-Hänger vor Capture über Wait
beendet; wegen Reflow einmalige Wiederholung der Geräteabfrage und neue
Scrollbargriffe verwendet. Keine falsche Audiostörung daraus abgeleitet.

511 eingefrorene Produkteingaben, Hash
`cb0a776479717cf6bad3099bd336912a274ae100389f1f2bef2894b922650287`;
sechs bestehende Quellen geändert, ein Vorbereitungsmodul ergänzt.
Finale Quellenliste `work/task155-android-live-ready-build-inputs-final.json`,
Bericht `work/task155-android-live-ready-verification.json`. Der frühere
Kandidatenstand mit fehlendem Android-Typverweis bleibt getrennt erhalten.
`.env`, Lockdatei, Debugschlüssel und main/HEAD/frischer Remote-main erhalten.
Keine frischen Kern-/Server-/Web-Suiten, normalen Windowsfenster-, physischen
oder Apple-Abnahmen behauptet. Keine Anhänge, Uploads, Commits oder Deployments.

Nächster Umsetzungspunkt ist Live-Steuerung bei ausgeschalteter Ablage,
danach Android-Datei-/Kamera-/Ausgabeparität und gemischte Sessions. Kalte
Handlerlatenz und Encoder-Neustartspitzen bleiben offene Leistungsbefunde;
die gemessene Nativebridge-Walltime ist kein physischer CPU-/Wärme- oder
Release-Nachweis und kein Grund, Integritätsgrenzen zu lockern. Gesamtticket
weiter Todo, unvollständig und nicht reviewbereit.
