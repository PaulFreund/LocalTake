# Liveaudio: Filterkosten und Android-Kaltstart

Stand 06.11.2026, TASK-0155. Die FIR-Verarbeitung des Live-Senders verwendet
jetzt sichere Schleifen über die beiden zusammenhängenden Slices seines
Ringspeichers. Ein eigener Windows-Debugvergleich zeigt weniger Rechenaufwand
bei exakt gleichen Samplebits und Opus-Paketen. Der Android-Kaltstart verliert
weiterhin Live-Daten; seine vollständige Behebung ist nicht nachgewiesen.

## Kleine Änderung am bestehenden Filter

Der bisherige Zugriff indizierte den `VecDeque` für jeden Koeffizienten neu.
`weighted_sum` prüft und teilt das Fenster einmal und summiert danach über
zwei Slices. Keine Kopie, zusätzliche Allokation, unsichere Indizierung,
SIMD-/Fast-Math-Annahme oder Änderung der Koeffizienten. Die f32-Multiplikations-
und Additionsfolge bleibt von links nach rechts erhalten, einschließlich der
negativen Null als Summenidentität.

Filterfenster, Phasen, Frequenzgrenzen, Resamplingpositionen, Opus-Einstellungen,
Pacing, acht Live-Blöcke/4096 Frames und 200-ms-Ablaufgrenze unverändert.
Die Rechnung betrifft den verfügbaren Live-Monozweig; Originalsamples,
Originalformat und deren Persistenz werden nicht verändert. Es gibt keine
Interpolation von Lücken oder zusätzliche erzeugte Originalsamples.

## Endlicher Vergleich in einem Windows-Testprogramm

Normaler unoptimierter nativer Testbuild mit Debuginfo; echte Filter- und
Opus-Implementierung, endliche zwei Sekunden synthetischer Mono-Sinus je Rate,
1024-Frame-Eingabeblöcke. Beide Berechnungen laufen im selben Programm mit
identischen Parametern. Sechs Paare je Rate, abwechselnd alte/neue und neue/alte
Reihenfolge. Referenzprüfungen wärmen die Pfade vor den Zeitvergleichen.

| Eingangsrate | Bisher, Median | Slice-Schleifen, Median | Faktor |
| --- | ---: | ---: | ---: |
| 48 kHz | 114,394 ms | 33,341 ms | 3,43 |
| 44,1 kHz | 113,627 ms | 33,767 ms | 3,37 |
| 96 kHz | 208,486 ms | 47,913 ms | 4,35 |

Zeiten umfassen Filter samt verschachteltem Opus-Aufruf, Test-Paketablage,
Timer- und Schleifenaufwand sowie Scheduling. Opus allein liegt im akzeptierten
Vergleich bei etwa 6,7–6,8 ms je Zwei-Sekunden-Eingabe. Kein reiner CPU-Zähler,
Echtzeit-/Kaltstart-, Release-, Handy- oder Wärmebenchmark. Insbesondere kein
entsprechender Android-Beschleunigungsfaktor daraus abgeleitet.

Je Rate liefern alter und neuer Pfad 99 gleiche Zeitpositionen und exakt
gleiche Samplebits und codierte Paketbytes. Jeder gemessene Lauf wird gegen
die alte Referenz geprüft. Weitere Prüfung aller Fenster über umlaufende
Ringgrenzen, verschiedener Filterlängen sowie positiver/negativer Null und
kleinster Subnormalwerte. Die bestehenden Prüfungen zu Raten, langen Positionen,
Blockgrenzen, Aliasunterdrückung, Inhalt und begrenzter Queue bleiben erhalten.
Alle 163 Clientprüfungen einschließlich ausdrücklich aktivierter endlicher
Probe bestanden; keine zeitabhängige Erfolgsgrenze.

Eine erste `range`-/Iteratorvariante war zwar sample-/paketgleich, zeigte aber
keinen Vorteil und wurde verworfen. Deren Messergebnis bleibt in
`work/task155-android-live-cost-filter-tests.log`. Akzeptierte abschließende
Messung samt Null-/Subnormalprüfungen:
`work/task155-android-live-cost-final-tests.log` und
`work/task155-android-live-cost-probe-proof.json`.

## Begrenzte Android-Diagnose

Android-Debug protokolliert nach Live-Workerende zusätzlich fünf feste
Zeitaggregate: Filteraufbau, Opus-Aufbau, gesamte Filterverarbeitung sowie
darin verschachtelte Opus- und Publikationskosten. Worker-lokale Zahlen, keine
zusätzliche gemeinsame Sperre/Queue, keine Ausgabe pro Audioblock oder Paket.
406/393/396 Byte pro beobachtetem Worker. Release enthält diese Messung nicht.

Bei einem Paketfehler kann Android-Debug außerdem Anker, erwartete Position,
vorherigen Paketzeitstempel und die auf denselben Validierungszeitpunkt
bezogene Sample-/lokale Zeit ausgeben. Keine PCM-/Paketdaten oder
Geräte-/Raum-/Peerkennungen. Die Prüfungen und Fehlerentscheidung bleiben
erhalten. Vier deterministische Fälle unterscheiden Rücksprung, Zukunft,
veraltete Korrelation und Ankerabweichung; nur das akzeptierte Präfix bleibt
zugelassen, ein später plausibler Wert belebt die fehlerhafte Quelle nicht.
Der Android-Zweig ist gebaut. Im folgenden Versuch trat kein natürlicher
Zeitstempelfehler auf; sein neuer Fehlertext ist dort deshalb nicht beobachtet.

## Tatsächliche drei Android-Läufe

APK `d75e21b8` mit bestehendem Debugschlüssel gebaut/signiert und unabhängig
auf ZIP-CRC, ARM64-ELF, 16-KiB-Ausrichtung, Activitysymbole und Bibliotheken
geprüft. 631 Cargoartefakte: Client/Kern und übrige Pakete opt0, SHA2 opt3,
Debug-/Overflowprüfungen aktiv, Original-Profiler aus. Fünf andere APK-Nutzdaten
einschließlich Dex bytegleich zum vorherigen APK `62ef0af8`. Reguläres Update
ohne Löschen der Appdaten.

Eigener API-36-AVD mit ARM64-Nativebridge auf x86_64, zwei CPUs/2 GiB,
WHPX/SwiftShader, Hostaudio/Kameras aus. Eigener Vue-/Edge-Empfänger
156.0.4314.58 ohne Quellen; privater Loopbackraum, flüchtiger Schlüssel,
keine externen STUN-/TURN-Dienste. Interner Mikrofoneingang bewusst gewählt,
angeforderte und aktive Route 8 bestätigt. OS-/Quellen-/Livefreigabe getrennt,
neuer leerer eigener Archivordner für den bestehenden Medienpfad; kein Take.

Ein kalter Start und zwei Fortsetzungen im selben verbundenen RTC-Link.
Drei Formatproben und drei gestartete Eingänge regulär auf ihrem
Besitzerthread geschlossen. Alle drei Läufe ausdrücklich pausiert.

| Lauf | Start bis Stopaufruf | Neue Überlaufblöcke | Neue Eingangslücken |
| --- | ---: | ---: | ---: |
| Kalt | 28,582 s | 78 | 96.256 Frames |
| Warm 1 | 21,499 s | 0 | 0 |
| Warm 2 | 34,129 s | 0 | 0 |

Kalt: drei Filter-/Encoderaufbauten nach Unterbrechungen. Filteraufbau maximal
281,049 ms, Opus-Aufbau 116,868 ms und ein Opus-Aufruf 907,272 ms.
Warme Filteraufbauten 7,873/2,070 ms, Opus-Aufbauten 0,830/6,547 ms;
größter warmer Opus-Aufruf 16,652/22,256 ms. Dies sind beobachtete Wandzeiten
einschließlich Nativebridge/JIT und Scheduling. Summen der verschachtelten
Phasen nicht addieren. Vor dem ersten Startaufruf lagen nach letzter
Streamöffnung zusätzlich 3,532 s, warm 50/15 ms. Diese vor dem Lesen liegende
Lücke ist durch die späteren Workeraggregate noch nicht erklärt.

Die vorhandenen Raumzähler sind kumulativ, die neuen Kosten pro Worker.
Der unabhängige RTP-Sender kann nach dessen Abschluss noch fortschreiten.
Kalt ein Opus-Busy-Ereignis und 87 übersprungene Subscriberpakete;
in beiden warmen Fortsetzungen keine weiteren davon. Maximale kumulative
RTP-Wakeup-Verspätung 353,487 ms. Keine Gleichsetzung dieser Zähler mit
Netzverlust oder Originaldateifehlern.

Vier akzeptierte gemeinsame Empfänger-/Decode-Momentaufnahmen:
61/300/306/306 Pakete, zusammen 973 Pakete / 934.080 endliche
Mono-/48-kHz-Samples. Der kalte Ausschnitt enthält 70 fehlende 20-ms-RTP-
Positionen. Die drei warmen Ausschnitte haben durchgehend 960-Sample-Abstände;
zweiter Präfix- und Schlussausschnitt überlappen nicht. Inbound-Netzverlust
jeweils null. Nur Paketgrößen/-hashes, Zeiten und Decodeaggregate gespeichert.
Nach letzter Pause über 5,076 s unverändert 3.961 Netzpakete / 479.521 Byte;
weiter steigende PLC-Samplezähler sind keine neuen Netzpakete. Trennen entfernt
den Peer. Das ist kein durchgehender verlustfreier oder physischer Nachweis.

## Erhalt und Fortsetzung

Bekannten SystemUI-Boot-Hänger vor Capture über Wait beendet. Ein früher
Eingabeversuch nutzte nach Reflow veraltete Feldkoordinaten; kein Raum oder
Audio geöffnet. Name vor dem ersten tatsächlichen Beitritt berichtigt,
Einladungsfeld und abgeschlossene Texteingabe danach geprüft. Der frühere
Empfangs-Timeout bleibt aus den Audiomessungen ausgeschlossen.

Elf alte Raumdateien und alle 671 Archivdateien bytegleich erhalten. Ein neuer
Raumzugang regulär gespeichert: zwölf Raumdateien. Neuer Testarchivordner
enthält nur seine Sperrdatei. Quellen/Livewahl durch erneute Abfrage gesperrt,
Ablage aus, Mikrofonrecht und Testflags entfernt, ursprüngliche IMEs exakt
wiederhergestellt, Test-IME/Weiterleitung entfernt. Produkt/Web/Vite/Koordinator/
Emulator/ADB beendet; abschließende Prozess-/Portprüfung leer, fremde Prozesse
unberührt. 18 eindeutige eigene Builddateien verlustfrei komprimiert und
nachgehasht, nichts gelöscht/verschoben. Testcache zwischen zwei Prüfständen
regulär neu gebaut; für dessen Endstand gilt der letzte Komprimierungsbeleg.
Die abgewiesene rekursive Cachebereinigung wurde nicht wiederholt.

Bericht `work/task155-android-live-cost-verification.json`, Prüfer
`work/task155-android-live-cost-check.json`, Fortsetzung
`work/task155-android-live-cost-next-work.json`. 509 vor dem Androidbuild
eingefrorene Produkteingaben, fünf vorhandene Quelldateien geändert und ein
kleines Diagnosemodul ergänzt. .env/Lock/Debugschlüssel und main erhalten.

Nächster Schritt: die 3,532-s-Lücke zwischen Öffnung und Start getrennt von
kaltem Filter-/Encoderaufbau und erstem Opus-Aufruf messen. Eine begrenzte,
abbrechbare Vorbereitung vor Aufnahmebeginn prüfen; erst mit Vergleich
übernehmen. Keine Nutzersamples verwerfen/fälschen, keine Limits lockern,
keinen Codec mit versteckten Samples für echte Originale beeinflussen.
Die Ursachen früherer Zeitstempelfehler und allgemeine Behebung kalter
RTP-Lücken bleiben offen. Weitere Android-Datei-/Kamera-/Ausgabeparität,
Live bei Ablage aus, physische Edge-/OEM-/API26–35-/Apple-Abnahmen und genauer
Stop-Sampleschnitt stehen weiterhin aus. Gesamtticket Todo, nicht reviewbereit.
