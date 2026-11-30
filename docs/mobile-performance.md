# Edge-Leistung: Messungen und Prüfgrenzen

Aktueller Auftragsstand 12.11.2026, TASK-0155 / 355/356: Der Nutzer hat in
Ticketkommentar 759 reale Handy-/Wärmetests ausdrücklich gestrichen und übernimmt
die Prüfung der nativen Apps, sobald sie bereit sind. Es wird keine weitere
Web-Handy-/Thermikprüfung angefordert und kein physischer Pass oder gemessener
Temperaturgewinn behauptet. Native Implementierung kann unabhängig fortgesetzt
werden. Die sparsame Livewahl und der PCM-/Recorder-Cleanup sind Bestandteil des
in 354 freigegebenen produktiven Web-/Koordinator-Releases.

Die nachfolgenden Werte stammen unverändert aus 336: drei eigene Desktop-/OPFS-
Benchmarkbuilds mit Produktionssemantik und ausschließlich im Test exponierter
Laufzeit. Kontrolle ohne I/O-Zähler, mit Zählern, erneut ohne Zähler; alle drei
bestanden. Sie messen die damaligen Schutzgrenzen 327–330 mit Koordinator 332 und
ersetzen weder einen physischen Handytest noch eine vollständige CPU-Bilanz.

## Desktop-/Journal-Nachmessung vom 12.11.2026

ENVY, Ryzen 7 4700U, acht logische Prozessoren, Windows, Edge 157.0.4341.46.
Je zwei frische diskbasierte Profile mit Browser-Testkamera/-mikrofon, GPU erlaubt,
normale Hintergrundtimer, kleines Layout 412×915/DPR 1, isoliertes OPFS und eigener
Loopback-Koordinator. Drei Läufe nacheinander; je 15 Sekunden Anfangs-Warmup,
zwei Sekunden vor jedem der zwei 20-Sekunden-Aufnahmefenster. Keine V8-Profile
oder Prozess-RAM-Abfrage im CPU-Fenster. DEV=false/PROD=true/mode=production
in allen sechs Seiten geprüft. Die gewünschte Qualität bleibt 1080p/20 Mbit/s;
tatsächlich 1920×1080 bei 20 fps, gespeichertes PCM-F32 mit 48 kHz stereo aus
einem künstlichen 44,1 kHz-Stereoeingang. Die Zielbitrate ist keine Dateibitrate.

| Lauf / Fenster       | Beobachtete CPU-Kerne Host / Gast | Gesamter Host: belegte Kerne | Prozesse im Fenster beendet: Host / Gast |
| -------------------- | --------------------------------: | ---------------------------: | ---------------------------------------: |
| Kontrolle vorher / 1 |                       1,11 / 0,99 |                         6,21 |                                    0 / 0 |
| Kontrolle vorher / 2 |                       1,15 / 1,14 |                         4,66 |                                    1 / 1 |
| Zähler an / 1        |                       1,19 / 1,18 |                         6,20 |                                    0 / 0 |
| Zähler an / 2        |                       1,15 / 1,16 |                         4,99 |                                    1 / 1 |
| Kontrolle danach / 1 |                       1,13 / 0,98 |                         6,17 |                                    0 / 0 |
| Kontrolle danach / 2 |                       1,27 / 1,29 |                         6,78 |                                    1 / 1 |

Die Prozesswerte sind CDP-Zählerdifferenzen pro Wandzeit, keine vollständige
CPU-Bilanz: jeweils im zweiten Fenster endet ein Edge-Helfer
entity_extraction_service.mojom.Extractor; dessen letzter CPU-Zähler fehlt.
Hostkonkurrenz und WebRTCs eigene Anpassung bleiben sichtbar: trotz festgehaltener
Anwendungs-Netzstufe 0 wechselt Livevideo zwischen 320×180 und 1280×720,
zeitweise mit Bandbreitenbegrenzung. Livevideo meldet libvpx und
powerEfficientEncoder=false. Im instrumentierten Lauf ist der tatsächliche
Aufnahme-Video-Worker 3 über seine I/O-Kontextkennung zugeordnet und meldet
MediaFoundationVideoEncodeAccelerator (AMDh264Encoder). Alte Probe-Meldungen
werden nicht als zusätzliche aktive Encoder gezählt. Kein kausaler Nachweis
einer CPU-Ersparnis oder genauer Zählerkosten.

Der instrumentierte Lauf bestätigt 96 Segmente, 24 je Quelle. Die nur in diesem
Testbuild eingefügten Hüllen messen die echten unveränderten Immutable-Aufträge
und Promise-Abschlüsse von Öffnen, Schreiben, Close und Rücklesen:

| Dateiart       | Vollständig geprüfte Aufträge |  Nutzbytes | Mittel des gesamten Auftrags | Größter Auftrag |
| -------------- | ----------------------------: | ---------: | ---------------------------: | --------------: |
| Journal        |                            96 |     55.306 |                    35,632 ms |        135,2 ms |
| Originalmedium |                            96 | 42.836.834 |                    46,502 ms |        281,3 ms |
| Segmentbeleg   |                            96 |     55.306 |                    36,133 ms |        146,6 ms |

Je Dateiart auch 96 erfolgreiche Öffnungs-, Schreib-, Close- und Rückleseaufrufe;
kein fehlgeschlagener oder am Ende aktiver Auftrag. Wandzeiten enthalten Sperren,
Prüfsummen, Warten, Dateiarbeit und Messhülle. Unterstufen liegen im Gesamtauftrag;
Worker überlappen. Diese Werte sind keine CPU- oder reine Datenträger-Servicezeit.
Über alle drei Läufe maximal beobachteter Sicherungsrückstand 0,8794 Sekunden,
größte gemeldete Queue 768.000 Bytes; Stichproben, keine allgemeinen Obergrenzen.
Final jeweils null Recorderworker aktiv. Keine gemeldeten Recorderfehler,
unbehandelten Runtime-/CSP-Ausnahmen oder Long Tasks in den Messfenstern.

Alle drei Läufe zusammen: sechs vollständige Teilnehmerinventare mit 288
verifizierten Segmenten; 271 schon vor Stop frisch geprüfte Anfangssegmente
danach identisch. Bestätigter RTC-Transfer, sechs wiederholte Exporte mit gleichen
zwölf Archivmediendateien, Chunkhashes und Änderungszeiten. Vollständige
Rohbestände dürfen nach bestätigtem Export regulär ausgemustert werden. Sechs
normale Browser-Exit 0 sowie Ende der beobachteten eigenen Browser-/Helfer- und
Koordinator-Lebenszeiten geprüft. Kein harter Abbruch. Alle drei ursprünglichen
Treiberaufrufe tatsächlich Exit 0; keine ausgeschlossenen Anläufe in 336.

Die Kontrollbundles samt Inlineworker sind nach Normalisierung genau zweier
Kopien desselben Buildzeitstempels bytegleich; CSS/Worklet identisch. Alle 1000
bisher ausgewählten Eingaben vor und nach der Messreihe exakt. Der separat
geprüfte vorhandene Diagnostikhelfer wird im finalen Index ausdrücklich ergänzt.
Vites sichtbare Revisionskennung fällt bei diesen Benchmarkbuilds auf den alten
Git-HEAD zurück; sie ist kein Hash des geänderten Arbeitsbaums. Maßgeblich sind
Quellpins und sourceSha256 im Ergebnis, nicht diese UI-Kennung. Die Messung 190
vom 08.11. bleibt historische Basis und wird nicht mit 336 zu einer gemeinsamen
Abnahme zusammengezählt.

**Physisches Pixel, Akku/Temperatur, echte Sensoren, gewählter nativer Ordner,
OS-Suspend und unabhängiger Mediendecoder bleiben offen.** Diese Messung begründet
keine Qualitäts-, Persistenz- oder Schutzfristenänderung. Der vorbereitete echte
Windows-Ordnerlauf wartet konkret auf Bedienzeit zu Ticketfrage 735; kein Testfenster
bleibt offen. Anleitung und unbenutzte Konfiguration aus 335 gelten weiterhin.
Ohne neue Bedingungen wird die Vergleichsreihe nicht unverändert wiederholt.
Der gesamte [Abnahmestand](acceptance.md) bleibt offen; 174/175 bleiben geschlossen.

Maßgeblich: work/task155-turn336-measurement.json mit gepinnten Originalergebnissen,
Konfigurationen und tatsächlichen Prozessenden; work/task155-turn336-checkpoint.json
enthält den Fortsetzungspunkt. Keine Artefakte angehängt. Die folgenden Abschnitte
bewahren ältere Versuche mit ihren jeweiligen Quellen und Bedingungen.

## Reproduzierbarer Desktop-Aufbau

ENVY: Ryzen 7 4700U, acht logische Prozessoren, 15,4 GiB RAM, Windows;
Desktop Edge 156.0.4314.58. Zwei getrennte persistente Testprofile, je eine
Browser-Testkamera und ein Testmikrofon. Tatsächlich geliefert: 1920×1080 bei
20 fps sowie Stereo bei 44,1 kHz; gewählt ist das Originalprofil 1080p mit
20 Mbit/s Zielbitrate. Die Zielbitrate ist keine gemessene Dateibitrate.

Produktionsclient mit ausschließlich im Benchmark hinzugefügtem Zugriff auf
Laufzeit und isoliertes OPFS, eigener lokaler Rust-Koordinator im HTTP-
Entwicklungsmodus. Keine Entwicklungsansichten im Client. Die Instrumentierung
ist kein Bestandteil des normalen Releasebuilds. TURN und Telemetrie sind aus.
Alle Medien sind synthetisch; keine echten Kamera-/Mikrofonaufnahmen.

Headless Edge erlaubt GPU-Nutzung und verwendet normale Hintergrundtimer;
`--disable-gpu` und die Timer-Ausnahmen der Wiederaufnahmetests fehlen. Die mobile
Ansicht hat 412×915 CSS-Pixel bei DPR 1. Das ist Desktop Edge mit kleinem Layout,
kein Androidgerät. GPU-Funktionsstatus nennt Video-Encode/-Decode als aktiviert,
liefert aber keine Accelerator-Profilliste. Daraus wird keine tatsächliche
Hardwarekodierung der Originale abgeleitet. WebRTC meldete in diesem Lauf
`libvpx` und `powerEfficientEncoder/Decoder: false`.

15 Sekunden anfänglicher Warmup, zwei Sekunden vor jedem 20-Sekunden-Fenster.
Live-Pause ist der bestehende ausdrückliche Bedienbefehl; vor Aufnahme wird sie
zurückgenommen. Das Sammlungsfenster ist auf 128 kB/s je Sender gedrosselt. Danach
stellt der aktuelle Treiber zur Integritätsprüfung die normale Anwendungsrate
wieder her. Das erste vollständige Basisexperiment blieb auch dabei gedrosselt.
Das Messfenster
enthält Stop/Finalisierung und gegebenenfalls automatischen Export; es ist kein
isolierter Netzwerkdurchsatztest. Der Lauf verlangt am Ende vollständige
Inventare aller Teilnehmer und abgeschlossene Sammlung/Export.

Die folgenden Befehle dokumentieren den damaligen Treiber vom 02.11.2026. Die JSON-Konfiguration des Journal-Treibers steht im Abschnitt „Journal-I/O-Prüfung vom 08.11.2026“.

```powershell
# Vorhandenen Debugkoordinator voraussetzen; keine parallelen Builds/Tests.
$env:LOCALTAKE_PERF_SECONDS = '20'
$env:LOCALTAKE_PERF_PEERS = '2'
$env:LOCALTAKE_POWERSHELL = (Get-Process -Id $PID).Path
node scripts/performance-smoke.mjs work/performance-baseline.json
# Native Prozess-Lebensdauer mit stummer synthetischer Audioquelle:
node scripts/worklet-lifecycle-smoke.mjs
```

CPU = Summe der Prozess-CPU-Zuwächse geteilt durch gemessene Wandzeit; 1,0 bedeutet
einen vollständig ausgelasteten logischen Kern. CDP definiert `cpuTime` als
kumulative Thread-CPU-Zeit in Sekunden. Bereits beendete Prozesse fehlen in
dieser Summe und werden deshalb separat gezählt.
[Primärquelle: CDP SystemInfo](https://github.com/ChromeDevTools/devtools-protocol/blob/master/pdl/domains/SystemInfo.pdl).

Zusätzlich: CPU je Prozessart, Hauptthread-Task-/Scriptzeit, JS-Heap, native
Prozess-Private-Bytes und summierte Working Sets, Layouts, DOM-Mutationen,
Levelabfragen, Long Tasks, Video-Frames und WebRTC-Statistik. JS-Heap ist kein
Gesamt-RAM; Private Bytes sind kein reiner Residentwert, summierte Working Sets
können gemeinsame Seiten mehrfach zählen. Der Speichersampler läuft außerhalb
des CPU-Fensters und darf mit einem ausdrücklich fehlenden Messwert ausfallen.
Codec-/Treiber-/Audio-Workerarbeit ist nicht vollständig in den Hauptthread-
Scriptzeiten enthalten.

## Erste Basis vor der Worklet-Korrektur

Vollständiger Lauf am lokalen Quellstand `910dbc6d1ad0…` (SHA-256 über Client- und
Protokollquellen, damals nur TS/Vue/CSS). Der aktuelle Treiber erfasst zusätzlich
JS einschließlich PCM-Worklet und nennt die erfassten Erweiterungen im Ergebnis.
CPU-Werte je Browser, nicht Prozent des gesamten Achtkernrechners:

| Fenster | Host: CPU-Kerne | Gast: CPU-Kerne | Host/Gast: Private MiB |
| --- | ---: | ---: | ---: |
| Leerlauf | 0,15 | nicht gemessen | 296 / – |
| Lokale Vorschau | 0,29 | nicht gemessen | 384 / – |
| Live-Lobby | 0,59 | 0,53 | 456 / 464 |
| Live pausiert | 0,35 | 0,34 | 458 / 460 |
| Aufnahme | 1,55 | 1,50 | 572 / 543 |
| Sammlung/Finalisierung/Export | 1,49 | 1,18 | 629 / 657 |
| Lobby nach Sammlung | 0,99 | 1,00 | 525 / 526 |

Die geschlossene mobile Einrichtung erzeugte in allen Fenstern null
Levelabfragen. Es gab keine beobachteten Hauptthread-Long-Tasks; während der
Aufnahme lagen dessen Scriptzeiten bei rund 0,06 Sekunden je 20-Sekunden-Fenster.
Das weist auf wesentliche Arbeit außerhalb dieses Hauptthread-Scriptmaßes hin,
identifiziert aber noch keine Ursache der Pixel-Wärme. Native Live-Encoder,
Originalencoder, Audio- und Videoverarbeitung laufen parallel. Liveauflösungen
änderten sich durch vorhandene Bandbreitenanpassung, und Edge startete eigene
Hintergrunddienste. Die höhere spätere Lobbylast beweist deshalb keinen Leak.

## Behobene Processor-Lebensdauer

Der PCM-Processor gab auch nach Stop weiterhin `true` zurück. Das hält laut
[Web-Audio-Spezifikation](https://webaudio.github.io/web-audio-api/#AudioWorkletNode)
seinen aktiven Quellstatus aufrecht. Er beendet jetzt nach dem letzten PCM-Block
und der Endmeldung die Verarbeitung; späte Start-/Connectnachrichten reaktivieren
ihn nicht. Fehlerpfade beenden ihn ebenfalls. Session-Cleanup entsorgt zusätzlich
Port, Ziel und Pufferpool. Originalauflösung, Bitrate und PCM-Format bleiben gleich.

Der native Browservergleich hielt den stummen Ausgang verbunden und trennte nach
Stop den synthetischen Eingang. Im 400-ms-Beobachtungsfenster gab es **152 weitere
Processing-Aufrufe vorher, null danach**. Beide Varianten lieferten PCM und End;
die Modellregression prüft zusätzlich die exakten letzten Samples. Keine
unbehandelten Browserausnahmen oder CSP-Verstöße. Das belegt diesen konkreten
Lebensdauerfehler, keine prozentuale Akku-/Temperaturverbesserung des Handys.

## Nachmessung nach der Korrektur

Vollständiger zweiter Lauf am Quellstand `6b8fc0605666…`: wieder zwei vollständige
Originalinventare gesammelt und exportiert, keine unbehandelten Ausnahmen oder
CSP-Verstöße. Kein Quellencheck startete während der acht erfassten Fenster.

| Fenster | Host: CPU-Kerne | Gast: CPU-Kerne | Host/Gast: Private MiB |
| --- | ---: | ---: | ---: |
| Leerlauf | 0,04 | nicht gemessen | 307 / – |
| Lokale Vorschau | 0,26 | nicht gemessen | 399 / – |
| Live-Lobby | 0,52 | 0,57 | 461 / 471 |
| Live pausiert | 0,47 | 0,43 | 450 / 470 |
| Aufnahme | 1,55 | 1,48 | 593 / 583 |
| Sammlung/Finalisierung/Export | 1,57 | 1,24 | 746 / 695 |
| Lobby nach Sammlung | 0,88 | 0,89 | 515 / 504 |
| Danach Live pausiert | 0,31 | 0,31 | 506 / 502 |

Die Gesamtlast beim Aufnehmen ist praktisch unverändert. Auch der Leerlauf ohne
Recorder schwankt zwischen den Läufen; spätere Lobbyfenster liegen wegen der
geänderten Rate außerhalb des Messfensters zu unterschiedlichen Zeitpunkten.
Zusammen mit Liveanpassung und Browser-Hintergrundarbeit erlauben diese kurzen
Einzelläufe keine belastbare kausale Gesamt-CPU-Ersparnis. Der konkrete Fortschritt
ist die im kontrollierten Audiovergleich bestätigte beendete Processor-Lebensdauer.
Der zusätzliche späte Pausenvergleich zeigt einen wesentlichen Liveanteil der
verbleibenden Browserlast; er beweist keine vollständige Ressourcenfreiheit.

Ein vorheriger Nachlauf erreichte die Sammlungsdeadline unter fortgesetzter
Drosselung nicht; beide Recorder hatten bereits vollständig gespeichert. Dieser
Anlauf zählt nicht als erfolgreicher Gesamtvergleich. Der abschließende Lauf
stellt nach dem unverändert gedrosselten Messfenster die Anwendungsrate wieder
her und verlangt anschließend ausdrücklich beide vollständigen Inventare.
Beide vollständigen Läufe meldeten auffällige Video-Framezeitabstände; vorhandene
Frames und ihre Zeitstempel bleiben erhalten. Daraus wird keine lückenlose
20-/30-fps-Erfassung oder physische Langzeitstabilität behauptet.

## Codec-/Workerdiagnostik und ausdrückliche Live-Wahl

Ein weiterer vollständiger Zweiprofil-Lauf erfasste per CDP auch die Recorder-
Worker und Medienimplementierungen. Die Originalencoder meldeten
`MediaFoundationVideoEncodeAccelerator (AMDh264Encoder)` mit
`kIsPlatformVideoEncoder: true`, während das Livevideo `libvpx` mit
`powerEfficientEncoder/Decoder: false` nutzte. Das ist beobachtete Desktop-
Implementierung, keine Aussage zum Pixel. Historische Media-Properties bleiben
im Bericht enthalten und zählen nicht als aktive Encoder. Die Workerzahl lag
bei zwei je Browser während Aufnahme und null nach Stop/Sammlung. Der gemeinsame
48-kHz-Audiokontext blieb für die noch ausgewählten Livequellen aktiv.

V8-Profile erfassten Seite und beide Worker im selben Take. Die Abtastungen lagen
überwiegend im Idlezustand; native Codec-, Treiber-, GPU- und Audiothreads sind
damit nicht separat gemessen. Die angegebenen Sample-Zeitabstände sind Wandzeit,
keine präzise Thread-CPU-Zeit. Damit gibt es keinen Anlass, die Integritätsprüfung
oder Originalqualität zugunsten vermuteter JS-Kosten zu reduzieren.
[CDP Profiler](https://github.com/ChromeDevTools/devtools-protocol/blob/master/pdl/js_protocol.pdl),
[CDP Media](https://github.com/ChromeDevTools/devtools-protocol/blob/master/pdl/domains/Media.pdl).

Während derselben laufenden Originalaufnahme lag die CPU zuerst bei 1,60/1,68
Kernen (Host/Gast), nach ausdrücklicher voller Live-Pause bei 0,99/1,00 und nach
Live-Fortsetzung bei 1,68/1,76. Beide vollständigen Originalinventare wurden
gesammelt/exportiert; es gab keine unbehandelten Ausnahmen oder CSP-Verstöße.
Dieser Vergleich betrifft die bestehende Pause auch des Live-Audios.

Neu ist die standardmäßig ausgeschaltete Wahl **„Live-Kamera sparsam senden“**:
Sie begrenzt nur die eigene gesendete Live-Kamera auf höchstens 15 fps,
800 kbit/s und eine längste Bildkante von 640 Pixeln. Eine bereits strengere
Netzanpassung bleibt erhalten. Der Encoder darf bei Ressourcenmangel weiter
reduzieren; Zielgrenzen garantieren keine tatsächlich erreichte Framerate.
Die Wahl ändert keine Capture-Constraints und keine Originalspuren. Live-Audio
und Bildschirmfreigabe werden dabei nicht umkonfiguriert. Eingehende Kameras
werden nur kleiner, wenn deren jeweiliger Sender diese Wahl trifft. Zurückschalten
stellt das bestehende adaptive Standard-Liveprofil wieder her; Quelle und
Originalrecorder laufen durch. Parameteränderungen pro Verbindung werden
serialisiert, ausgemusterte Verbindungen erhalten keine nachträgliche Änderung.
[WebRTC-Senderparameter](https://w3c.github.io/webrtc-pc/#rtcrtpencodingparameters).

Der Treiber kann für einen kontrollierteren Vergleich die vorhandene
Live-Netzprofilwahl auf Stufe 0 halten; die tatsächlichen Auflösungen/FPS stehen
weiterhin in den WebRTC-Daten. `LOCALTAKE_PERF_DIAGNOSTICS=1` aktiviert Media- und
V8-Profile sowie Live/Pause/Live und Standard/Sparsam/Standard im selben Take.
`LOCALTAKE_PERF_FOCUS=1` begrenzt den Ablauf auf die drei letzten Aufnahmefenster
mit abschließender Integritätsprüfung. Die Oberfläche selbst schaltet die neue
Wahl; der Bericht erfasst anschließend ihre tatsächlich gesetzten Sendergrenzen.
Ein lokales Bild prüft das 412×915-Layout, ohne es extern anzuhängen.
`LOCALTAKE_PERF_MEMORY=0` lässt die zusätzlichen PowerShell-RAM-Sampler aus;
JS-Heap und freie Hostspeicherwerte bleiben verfügbar. Der Treiber erfasst nun
auch die gesamte Host-CPU-Last, damit fremde Last nicht unsichtbar bleibt.

Ein vollständiger erster Vergleich mit **beiden** Teilnehmern in derselben Wahl
am Quellstand `dc0a5497d8a3…` lieferte folgende 20-Sekunden-Fenster. Die Originale
blieben durchgehend 1920×1080, nominell 20 fps mit 20-Mbit/s-Ziel und PCM-F32,
Stereo, 48 kHz; der Eingang hatte weiterhin 44,1 kHz. Beide vollständigen
Originalinventare wurden gesammelt/exportiert, ohne unbehandelte Ausnahmen oder
CSP-Verstöße. Wiederum zwei Recorderworker während Aufnahme und null nach Stop.

| Live-Kamera während desselben Takes | Host: CPU-Kerne | Gast: CPU-Kerne | Gemeldetes gesendetes Livevideo |
| --- | ---: | ---: | --- |
| Standard nach Live-Fortsetzung | 1,77 | 1,75 | 1280×720, 18–19 fps |
| Sparsam, über die Oberfläche gewählt | 1,06 | 1,06 | 640×360, 14–15 fps |
| Standard wiederhergestellt | 1,68 | 1,67 | 1280×720 |

ENVY hatte in diesem Lauf hohe gesamte Hostauslastung; auch fremde Compiler-
Prozesse wurden beobachtet und nicht gestoppt. Deshalb sind dies Beobachtungen
unter Konkurrenz, keine isolierte prozentuale CPU-Garantie. Die Absenkung der
Live-Geometrie/FPS ist direkt belegt; Pixel-Akku oder Temperatur sind es nicht.
Framezeit-Warnungen bleiben erhalten und begrenzen die Aussage zur lückenlosen
Erfassung. Für eine Einzelwahl nur am Pixel ist auch nicht dieselbe gesamte
Ersparnis belegt: Die anderen Sender bleiben dabei in ihrer bisherigen Qualität.

Die Wiederholung am abschließenden Quellstand `56e21467f79e…`, einschließlich
serialisierter Parameteränderungen, bestand ebenfalls: zwei vollständige
Originalinventare gesammelt/exportiert, null unbehandelte Ausnahmen/CSP-Verstöße,
unveränderte Originalmetadaten und zwei → null Recorderworker je Browser.

| Fokussierte Wiederholung, je 20 Sekunden | Host: CPU-Kerne | Gast: CPU-Kerne | Gesendetes Livevideo |
| --- | ---: | ---: | --- |
| Standard | 1,70 | 1,67 | 1280×720, 19 fps |
| Sparsam | 1,25 | 1,28 | 640×360, 15 fps |
| Standard wiederhergestellt | 1,67 | 1,65 | 1280×720, 20 fps |

Auch hier war der Host mit etwa 7,6–7,9 von acht Kernen stark ausgelastet.
Die beobachtete Absenkung ist wiederholbar, ihr Betrag variiert; keine allgemeine
Prozent-, Akku- oder Wärmezusage. Die normalen RAM-Hilfsprozesse waren in beiden
Vergleichsläufen aus. Beispiel für die fokussierte Wiederholung:

```powershell
$env:LOCALTAKE_PERF_PEERS = '2'
$env:LOCALTAKE_PERF_DIAGNOSTICS = '1'
$env:LOCALTAKE_PERF_MEMORY = '0'
$env:LOCALTAKE_PERF_FOCUS = '1'
node scripts/performance-smoke.mjs work/performance-focused.json
```

Zusätzliche Messgrenze: Im Sparsam-Fenster des ersten Vergleichs endete je ein
Browserprozess, in der Wiederholung zwei beim Host/einer beim Gast. Deren letzte
CPU-Zeit fehlt in den Summen; diese Werte sind deshalb unvollständig. Die
Renderer-Prozessart fiel ebenfalls: etwa 0,95/0,96 → 0,50/0,50 → 0,97/0,98 im
ersten Vergleich und 0,89/0,90 → 0,57/0,57 → 0,97/0,97 in der Wiederholung.
Die Kombination mit den tatsächlich reduzierten Liveframes stützt die Entlastung,
erlaubt aber keine exakte gesamte Sparquote. Der Treiber speichert künftig die
CPU-Zähler je Prozess an beiden Fenstergrenzen und die beendeten Prozessarten;
in den bisherigen Berichten bleiben nur deren Anzahl und die CPU-Prozessarten.

## Vier Profile: fehlgeschlagener Lastversuch

Vier gleichzeitig auf ENVY laufende Profile lieferten drei aktive Live-Kamera-
Sender und -Empfänger je Teilnehmer. In der Lobby lagen die Browser bei
1,00/1,14/1,07/1,04 CPU-Kernen, nach voller Live-Pause bei 0,42/0,41/0,46/0,43.
Alle Seiten meldeten `visible`. Bei paralleler Originalaufnahme gerieten
jedoch **alle vier** über die Acht-Sekunden-Sicherungsgrenze. Sie beendeten ihre
betroffenen Spuren mit sichtbarem Teilstatus; etwa 10–12 Sekunden waren gesichert.
Die finale Sammlung/Exportprüfung bestand nicht. Die niedrigeren CPU-Werte
nach diesen Abbrüchen gelten ausdrücklich nicht als Aufnahmevergleich.

Alle vier RAM-Sampler verfehlten ihre Frist; Host-/Worker-I/O-Diagnostik wurde
erst anschließend ergänzt. CPU-/GPU-/Ablagekonkurrenz und Messbeobachter sind
noch zu unterscheiden. Vier Browser auf demselben ausgelasteten Achtkernrechner
ersetzen weder vier getrennte Rechner noch Pixel-Leistung. Der neue Treiber
speichert Recorderfehler und beendet einen solchen Aufnahmevergleich sofort,
statt ihn nur an einer späteren Sammlungsdeadline scheitern zu lassen.

## Fortsetzung ohne RAM-Sampler und Recorderfreigabe

Die Wiederholung mit Standard-Livevideo **ohne RAM-Hilfsprozesse** und mit
Media-/I/O-Diagnostik scheiterte ebenfalls. Drei Audioquellen und eine Videoquelle
überschritten die Sicherungsgrenze; die dritte Profilinstanz hatte im Messfenster
noch beide Quellen aktiv. Alle vier Originalencoder meldeten AMDs Plattform-
H.264-Implementierung. Die gesamte Hostlast lag nahe acht von acht Kernen,
freier Speicher am Ende des Aufnahmefensters bei etwa 3,6 GiB. Zuvor waren ohne
Benchmarkbrowser bereits etwa 2,6 Kerne belegt. Andere Dienste wurden nicht gestoppt.

Die sekündliche Timeline zeigte weiter fortschreitende Dateioperationen und
wachsenden Sicherungsrückstand: erste Audiofehler nach etwa 14,6/16,3/24,3 Sekunden,
3,84 MB Spitzenwarteschlange. Markierte einzelne I/O-Stufen waren bei der
Abtastung höchstens etwa 0,7–1,8 Sekunden alt; dies misst nicht alle intern
laufenden Operationen lückenlos. Der Sampler war somit nicht die einzige mögliche
Ursache. CPU-/GPU-/Ablagekonkurrenz bleibt von echten Viergerätemessungen getrennt;
der fehlgeschlagene Lauf liefert keinen gültigen Aufnahme-CPU-Vergleich.

Dabei wurde ein unabhängiger Lebensdauerfehler korrigiert: Einzelne fertige oder
fehlgeschlagene Recorderworker blieben bis zum Stopp der gesamten Sitzung bestehen.
Nach Fehlerstatus fordert die Sitzung nun den Stop nur dieser Quelle an, wartet
deren Schreibjobs ab und beendet den Worker nach `finished`. Fatalfehler räumen
ebenfalls auf; Audio-Graph/Ports werden freigegeben, andere Recorder und die
gemeinsamen Capture-Tracks bleiben erhalten. Drei neue Modellregressionen und
der vollständige native Browserlauf `source-lifecycle` prüfen Quellenteilstatus,
weiterlaufende Originale, zwei → ein Worker, Audio-Graph-Freigabe sowie Sammlung
und wiederholten Export bei erhaltenen Hashes. Dies ist keine gesamte CPU-
Ersparnisbehauptung nach einem Aufnahmeabbruch.

Auch die anschließende Vierprofil-Wiederholung mit **Sparsam von Beginn an**,
ohne RAM-Sampler und nach der Recorderfreigabe-Korrektur bestand nicht
(Quellstand `09ae8785f6f2…`). Im vierten Profil stoppte die Videoquelle an der
Acht-Sekunden-Grenze und bewahrte etwa 16,35 gesicherte Sekunden; dessen Audio
und beide Quellen der drei anderen Profile liefen zum Abbruchzeitpunkt weiter.
Die gesamte Hostlast lag im Aufnahmefenster wieder nahe acht Kernen. Sammlung
und Export wurden in diesem fehlgeschlagenen Aufnahmevergleich nicht abgenommen.
Aus weniger betroffenen Spuren gegenüber dem vorigen Lauf folgt keine kausale
Sparquote: Hostkonkurrenz und Quellstand waren nicht identisch. Beide neuen
Vierprofil-Läufe grenzen den RAM-Sampler als alleinige Erklärung aus, belegen
aber weiterhin weder einen erfolgreichen Viergerätebetrieb noch Pixel-Thermik.

## Noch offen

Wiederholung unter geringer Hostkonkurrenz und erfolgreicher Vierprofil-Vergleich
mit dokumentiertem Ressourcenbudget; echter
Pixel-8-Lauf mit Softwareständen, Batterie-/Thermikdaten soweit zugänglich,
Hintergrund/Sperre und Wiederkehr. Die vorhandene Quellenprüfung läuft nach
Erfolg im Fünf-Minuten-Abstand, nicht alle 15 Sekunden. Eine wirksame
Leistungsänderung darf die Originalqualität und sichere Persistenz nicht mindern.


## Journal-I/O-Prüfung vom 08.11.2026 (TASK-0155 / 190)

Drei frische Zweiprofil-Läufe prüfen den unveränderten aktuellen Client mit
erhaltenem Journal: Zähler aus, Zähler an, Zähler aus; je zwei 20-Sekunden-Fenster
während derselben Aufnahme. Edge 157.0.4341.42 auf ENVY, GPU erlaubt, normale
Hintergrundtimer, Browser-Testkamera/-mikrofon, isoliertes OPFS und gepinnter eigener
Loopback-Koordinator. Produktionsflags DEV=false/PROD=true werden in beiden Seiten
nach dem Vite-Build geprüft. Kein neuer Service-Worker- oder Native-/SDK-/Gerätebuild.
Ausgewählt und gespeichert: H.264 1920×1080, nominell 20 fps und 20 Mbit/s Ziel;
PCM-F32 mit 48 kHz und zwei Kanälen. Die erzeugte Testszene ersetzt keine reale
Kamera und erreicht nicht zwangsläufig die Zielbitrate.

Der Treiber verlangt jetzt eine JSON-Konfiguration mit gepinnter Serverdatei und
neuem direkten `work/performance-run-*`-Ordner. Client, Koordinator-Arbeitsordner,
leere `.env`, Profile und Ergebnis bleiben darin; kein gemeinsamer Buildpfad oder
ungeprüftes `target/debug`. Die Zusatzmessung wird nur im eigenen Testbuild in
Seite und Recorderworker eingefügt. Sie umschließt echte Promise-Abschlüsse für
Öffnen, Schreiben, Close und `readStableFile`, zusätzlich den gesamten unveränderten
Immutable-Auftrag. Der synchrone Fortschrittscallback bleibt unverändert. Begrenzte
Summen/Histogramme, direkte CDP-Snapshots und genau eine zusätzliche abschließende
Metriknachricht je Worker; kein Metrikstrom je Schreibphase.

| Lauf / Fenster         | Host / Gast: beobachtete CPU-Kerne | Gesamter Host: belegte Kerne | Beendete Prozesse Host / Gast |
| ---------------------- | ---------------------------------: | ---------------------------: | ----------------------------: |
| Zähler aus, vorher / 1 |                        1,14 / 1,12 |                         4,99 |                         0 / 0 |
| Zähler aus, vorher / 2 |                        1,23 / 1,23 |                         5,98 |                         1 / 1 |
| Zähler an / 1          |                        0,93 / 0,91 |                         4,24 |                         0 / 0 |
| Zähler an / 2          |                        1,19 / 1,17 |                         5,46 |                         1 / 1 |
| Zähler aus, danach / 1 |                        1,01 / 0,93 |                         4,30 |                         0 / 0 |
| Zähler aus, danach / 2 |                        1,19 / 1,24 |                         5,49 |                         1 / 1 |

Die Anwendungs-Netzprofilwahl ist auf Stufe 0 gehalten; WebRTCs eigene Anpassung
bleibt aktiv. Tatsächlich wechselten Live-Geometrie/Bandbreitenbegrenzung, unter
anderem 853×480 zu 1280×720. Originale behalten die oben genannten Parameter.
Hostkonkurrenz, diese Anpassung und fehlende letzte CPU-Zähler beendeter Prozesse
verhindern eine genaue Aussage zu Beobachterkosten oder einer CPU-Ersparnis.
Die beiden Kontrollbundles einschließlich Inlineworker sind nach Normalisierung
der zwei Kopien desselben Buildzeitstempels bytegleich; CSS und Worklet unverändert.
Der erste Kontrolllauf nutzt Snapshot a2, die späteren Läufe a3: nur der bei
ausgeschalteten Zählern übersprungene Instrumentierungszweig wurde korrigiert.
Keine Produktquelle unterscheidet sich.

Im instrumentierten Lauf wurden je Quelle 24 Segmente, insgesamt 96, bestätigt:

| Dateiart               | Vollständig geprüfte Aufträge | Nutzbytes dieser Dateien | Mittel des gesamten Auftrags | Größter Auftrag |
| ---------------------- | ----------------------------: | -----------------------: | ---------------------------: | --------------: |
| Schreibauftrag-Journal |                            96 |                   55.305 |                    36,275 ms |        582,9 ms |
| Originalmedium         |                            96 |               42.712.042 |                    42,716 ms |        589,4 ms |
| Segmentbeleg           |                            96 |                   55.305 |                    27,525 ms |        132,4 ms |

Für jede Dateiart wurden auch jeweils 96 erfolgreiche Öffnungs-, Schreib-, Close-
und Rückleseaufrufe erfasst; keine fehlgeschlagenen oder noch aktiven Aufträge am
Workerende. Journal und Beleg enthalten denselben kleinen Segmentbeleg; der
zusätzliche Datei-/Schließ-/Prüfaufwand ist damit belegt. Auftragszeiten umfassen
Prüfsumme, Sperren, Warten, Dateiarbeit und Messhülle. Unterstufen liegen darin;
Addition mit dem Gesamtauftrag würde doppelt zählen. Worker überlappen sich.
Die Zahlen sind keine CPU-Zeit, reine Datenträger-Servicezeit oder Stromausfallgarantie.
Der sekündliche Sampler sah höchstens 0,845 Sekunden Sicherungsrückstand;
größte gemeldete Queue 768.000 Bytes. Dies sind beobachtete Stichproben, keine
allgemeinen oberen Grenzen. Nach Stop waren in beiden Browsern null Recorderworker
aktiv. Aktuelle Video-Worker meldeten AMDs MediaFoundation-Encoder; Livevideo
meldete `libvpx` und `powerEfficientEncoder: false`. Historische Probeencoder werden
dadurch nicht zu gleichzeitig aktiven Encodern.

Alle drei qualifizierten Läufe: insgesamt sechs vollständige Teilnehmerinventare,
288 verifizierte Segmente, 270 vor Stop frisch geprüfte Segmente danach identisch
im empfangenen/exportierten Bestand, tatsächlicher RTC-Transfer `done`, sechs
wiederholte Exporte mit gleichen zwölf Archivmediendateien, Chunkhashes und
Änderungszeiten. Vollständige Rohbestände dürfen nach bestätigtem Transfer/Export
regulär ausgemustert werden; ihr Fortbestand wird nicht behauptet. Sechs normale
Browser-Exit0 und Ende der jeweils beobachteten eigenen Lebenszeiten geprüft;
Koordinatoren nur über behaltene eigene Handles nach zwei Identitätsbeobachtungen
beendet. Kein harter Browserabbruch, rekursiver Stopp oder manueller Medienabtrag.

Vorläufe bleiben getrennt erhalten: Ein vollständiger erster Lauf mit
`NODE_ENV=test` bestand Integrität/Cleanup, ist wegen aktiver Entwicklungszweige
kein Produktionsvergleich. Ein Instrumentierungsbuild scheiterte vor Browser-/
Koordinatorstart am mehrdeutigen Rückleseanker; danach gezielt auf die tatsächliche
Rückleseanweisung begrenzt und virtuelle Worker-Konstruktoren ausgeschlossen.
Postprocessing-Annahmen zu Stringquotes und einer einzigen statt zwei Kopien des
Buildzeitstempels wurden vor dem erfolgreichen Bundlevergleich korrigiert.

Dies ist eine aktuelle Desktop-/OPFS-Basis, kein Vergleich mit abgeschaltetem
Journal und kein Nachweis einer Pixel-Ursache. Kein unabhängiger Mediendecoder,
nativer gewählter Ordner, physisches Handy, Akku-/Temperaturwert oder OS-Suspend.
Die Messung begründet keine Änderung an Originalqualität, Persistenz oder
Sicherungsgrenzen. Reale Ordner-/Pixel-Bedingungen sind durch diesen Lauf nicht
nachgewiesen; der heutige Arbeitsstand steht im [Anforderungsabgleich](acceptance.md).
Lokale Details: `work/task155-journal-perf-measurement.json` und
`work/task155-journal-perf-verification.json`; keine Artefakte angehängt.

### Aufruf des dokumentierten Journal-Treibers

Passenden, zuvor geprüften Koordinator bereitstellen. Der folgende Aufruf erzeugt
eine neue Konfiguration und führt einen instrumentierten Lauf aus; für eine
Kontrolle mit neuen Pfaden `storageMetrics = $false` setzen.

```powershell
$taskPerfServer = (Resolve-Path 'target/debug/localtake-server.exe').Path
$taskPerfId = [guid]::NewGuid().ToString('N')
$taskPerfConfig = 'work/performance-config-' + $taskPerfId + '.json'
$taskPerf = @{
  root = 'work/performance-run-' + $taskPerfId
  server = @{ path = $taskPerfServer; bytes = (Get-Item -LiteralPath $taskPerfServer).Length
    sha256 = (Get-FileHash -LiteralPath $taskPerfServer -Algorithm SHA256).Hash.ToLowerInvariant() }
  mode = 'journal'; storageMetrics = $true; participants = 2; seconds = 20
  recordingWindows = 2; initialWarmupSeconds = 15; mediaDiagnostics = $true
  ioTimeline = $true; sampleMemory = $false; fixedLiveQuality = $true
}
[IO.Directory]::CreateDirectory((Join-Path (Get-Location).Path 'work')) | Out-Null
[IO.File]::WriteAllText((Join-Path (Get-Location).Path $taskPerfConfig),
  ($taskPerf | ConvertTo-Json -Depth 5), [Text.UTF8Encoding]::new($false))
$env:NODE_ENV = 'production'
node scripts/performance-smoke.mjs $taskPerfConfig
```
