# Android-Screen-Originale: Take, Präsentation und Archiv

## Vollständiger transferierter A6-Bestand exportiert /446

Den vollständigen Android-Gastbestand aus445 im normalen Windows-B5-
Sitzungsexport nach Neustart des erhaltenen Profils geprüft:31 Segmente,
270 Präsentationen (191 Erwerbungen/79 Holds),64,052480 s und720×1280.
MP4-Ausgabe2687319 Bytes. Alle kodierten Bildbytes einschließlich166-Byte-
Quellfakten, Zeitstempel und Dauern bytegleich zu den Originalsegmenten;
SPS/PPS und optionales colr erhalten.36 bekannte Android-Metadaten bytegleich.
Der interne Transferbeleg wird gemäß Exportpolitik nicht als Aufnahmemetadatum
kopiert und bleibt im Originalbestand erhalten.

Lokaler Edge157.0.4341.46 dekodiert alle270 exportierten sowie alle270
ursprünglichen Bilder in voller gespeicherter Auflösung. Alle96×96-RGBA-
Stichproben-Hashes, Zeitstempel und Dauern gleich; keine Vollbilddateien.
Die Quellfakten belegen weiterhin Fertigstellungszeit und Holds, keine
Szenenbelichtung oder Raum-/Spurausrichtung. Im gesamten Sitzungsexport8
Segmente innerhalb und54 außerhalb der15-s-Uhrprojektion, keine automatische
Ausrichtung oder Originalfreigabe. Erneuter normaler Sitzungsexport erzeugt
keine Duplikate oder geänderten Ausgabedateien. Eigener AVD bleibt aus;
keine erneute Android-, Hardware-, Bildraten-, CPU- oder Thermikmessung.
Der bekannte Owner-Zeitfehler und die weiteren Abnahmeschritte bleiben offen.

Belege: work/task155-turn446-export-output-audit.json,
work/task155-turn446-pixel-decode-result.json,
work/task155-turn446-reexport-verification.json.


## Bytegenaue Konvertierung und vollständiger normaler A6-Take /445

Der fehlende444-Endzähler erklärt sich aus dem äußeren Raumloop:
active(owner,shared) kann den Owner-Fehler vor dem nächsten Stream-Aufruf
zurückgeben. Die bestehende stream-cost-failure-Meldung wird dann nicht
erreicht. Android mit Debug-Assertions protokolliert nun einmal in Stream::Drop
`stream-cost-end` mit erfolgreichen Konvertierungen, Maximum, Abstand
zum letzten ausgegebenen Bild, Lesefehler und Retirement-Marker. Die
Consumer-Freigabe, Pause/Drain und tatsächliche Thread-Joins bleiben.
Ein Retirement-Marker ist für sich kein Bereinigungsbeweis.445 beobachtet
diesen Abschluss beim normalen Stopp; der äußere Full-Endpfad wurde hier
nicht erneut reproduziert.

Der gemeinsame sichere BGRA→NV12-Kern durchläuft gleich große Zeilenpaare.
Bei vier gleichen deckenden Pixeln wird Y einmal berechnet, mit unveränderten
vierfachen Summen für zentriertes Chroma. Gemischte Blöcke nutzen die alten
vier Einzelberechnungen. Geometrie, Transfer-LUT, signed rounding, begrenzte
Werte und Alpha-Ablehnung vor jeder Ausgabe bleiben; kein Resize, Unsafe,
neuer Bildcache oder geänderter Puffer-/Zeit-/Qualitätsvertrag.

Das tatsächliche Produktionsmodul wurde im selben nativen Windows-MSVC-
Binary mit dem eingefrorenen Altstand verglichen: Optimierung3, Debug-
Assertions/Overflow-Checks, erwärmte LUTs, acht wechselnd angeordnete
Messpaare pro720×1280-Fall mit jeweils acht Aufrufen. Alle16.777.216
einfarbigen RGB-Werte und alle vier vollständigen Fälle sind bytegleich;
alle768 Alpha-Fälle werden vor einer Ausgabeschreiboperation abgelehnt.

| Fall | Alter Median ms | Neuer Median ms | Faktor |
| --- | ---: | ---: | ---: |
| Fläche |21,086406 |7,874200 |2,678 |
| Rauschen |23,764287 |17,110669 |1,389 |
| Mischblöcke |21,517625 |15,586194 |1,381 |
| Eigener AVD-UI-Screenshot |11,006575 |4,464031 |2,466 |

Der frühe Kandidat mit Rauschfaktor0,875 wurde nicht übernommen; sein
Messbeleg bleibt. Die gepaarten Ergebnisse isolieren den nativen Windows-
Konvertervergleich. Sie belegen keine entsprechende Verbesserung des
gesamten Android-Clients oder CPU-, Hardware- und Thermikwerte.
Zwei neue Rust-Regressionstests verwenden einen594-Byte-NV12-Golden aus
dem Altstand für18×22-Mischblöcke sowie alle768 Alpha-Positionen/Fälle.
Die übrigen Testnamen bleiben. Ein kompletter Owner-Gruppenlauf abortiert
nach synthetischen Live-Codec-Timeouts mit0xC0000409. In getrennter Prüfung
scheitert ein statischer Originalfall mit State; die drei betroffenen Fälle
bestehen später jeweils einzeln auf444 und445. Diese Fehler bleiben als
ungeklärte Ablaufprobleme erhalten, Fristen und Assertions unverändert.
147 Tests in vollständig abgeschlossenen anderen Gruppen bestehen.

Normale Windows-B5- und ARM64-A6-Builds tatsächlich beendet, Defaultfeatures
und vorhandener Android-Debugschlüssel. Die drei Encoder-Javaklassen sind
bytegleich zu A5; keine neue Ausführung der acht444-SDK-Profilfälle.
Eigener API36-x86_64-Software-AVD, ARM64-Native-Bridge,4 GiB/4 Kerne,
720×1280; explizit720p/8000000bit/s vor dem Gastbeitritt. Eigene synthetische
Windows-Fensterquelle1280×720, frische Quelle/SDR/Fertigstellungszeit/
Originalfreigaben; Screen live, Kamera und Mikrofon aus.

Regulärer gemeinsamer Host-Stopp: Android64,052480s,31 Segmente und
2706681 Medienbytes vollständig; Windows64,158215s,31 Segmente und
661020 Bytes vollständig. Kein Full im beobachteten Lauf. Die gesicherte
Dauer beschreibt die tatsächlich abgedeckte Quellzeit; gemeinsamer Stopp
und complete:true geben kein Raum-/Spuralignment frei.
Normaler automatischer Datenkanaltransfer:67 Dateien/2725073 Bytes;
jede Manifestdatei, Sender- und Empfängerquittung bytegleich, complete:true.
Kein neuer Export oder Pixeldecode in445.

Alle270 neuen AVC-Präsentationen aus31 Segmenten sind unabhängig demuxt
und alle166-Byte-Quell-/Fencetatsachen feldweise geprüft:191 neue Erwerbungen
und79 Holds, passende Aufnahmekennung/Revision/Geometrie, fortlaufende
Präsentationsintervalle, feste Anker, gemeinsame Clock-Bracket-Schnittmenge,
gültige Alters-/Dauergrenzen und unveränderte Bildtatsachen bei Holds.
Die30 alten Präsentationen aus442/444 wurden im selben Parser mitgeprüft.

Erste drei Konvertierungen67083/63210/32283µs, Originalkopien2529/1261/
1862µs. Encoder-Input67856µs gehört zum verworfenen Vorbereitungsbild,
134277/90498µs zu den ersten zwei echten Inputs. Ein Abschlussereignis:
191 erfolgreiche Konvertierungen, max112064µs, since_picture759715µs,
read_error=None, retirement=Some(Paused). since_picture enthält Aufrufer-,
Polling- und Abschlusszeit. Das Maximum umfasst erfolgreiche Konvertierungen,
keine CPU-Messung fehlgeschlagener Aufrufe. Keine owner-pressure-Meldung
im neuen Lauf. Gleiche nominelle VM-/Profilparameter wie444 reichen wegen
anderer Hostlast, UI-Inhalte und Bildankunft nicht für einen kontrollierten
Vorher-/Nachher-Nachweis des ganzen Clients.64s beweisen keine Dauerlast,
physische Geräte-/Edge-Leistung, Hardwarecodecs, Bildrate oder Wärme.

SystemUI-ANR beim Kaltstart erneut beobachtet und nach Wait bedienbar;
keine allgemeine ANR-Behebung. Acht Raumzugänge,146 Originaldateien und
zehn alte Exporte remote bytegeprüft, alle47 alten Originaldateien unverändert.
Alte104 lokale Originale und48 Exporte sowie444-Bestände bleiben erhalten.
Vor dem gezielten App-Stopp: Projektion null, kein Screen-Dienst und die
erfassten Aufnahme-TIDs4721/5000/5132 abwesend. Android-Exit0 nicht behauptet.
Windows-App und synthetische Quelle tatsächlicher Exit0; eigener AVD,
Weiterleitung und Koordinator beendet, IME exakt wiederhergestellt und nur
der eigene Eingabehelfer deinstalliert.8.342.062 logische Bytes eigene
Koordinatorkopie/Logs nach Sicherung entfernt. Gemeinsame ADB und fremde
Dienste unberührt. Bestehende Originale/Exporte und AVD-Userdaten bleiben.

Belege: `work/task155-turn445-p3-convert-benchmark-result.json`,
`work/task155-turn445-network-transfer-audit.json`, `work/task155-turn445-android-facts-current445.json`,
`work/task155-turn445-runtime-audit.json` und `work/task155-turn445-checkpoint.json`.
Nächste Schritte: vollständige neue Sitzung normal exportieren und
unabhängig prüfen; Owner-Zeitfälle kontrolliert absichern, aktuelle Mac-
Quellen neu bauen, weitere Medien-/Resume-/Unterbrechungs- und längere
Mischsitzungen prüfen. Gesamtauftrag Todo; iOS gemäß858 zurückgestellt.
Die folgenden Abschnitte dokumentieren frühere Stände.



## A5-Kostenmessung und erhaltene Teilaufnahme, TASK-0155 /444

Normaler A5-APK mit normalem Windows-B4-Host, getrennten Profilen und eigenem
Loopback-Koordinator. Android: eigener API36-x86_64-Software-AVD mit ARM64-
Übersetzung,4 GiB/4 Kerne,720×1280, frische vollständige Systembildschirm-
auswahl, separate SDR-/Fertigstellungszeit-/Originalfreigaben, Live aus.
Windows zeichnet nur das eigene1280×720-Fenster mit synthetischen4-Hz-
Änderungen auf. Kamera/Mikrofon bleiben aus. Explizite Hostwahl720p/8 Mbit/s;
CCodec bestätigt720×1280/30 und8000000 bit/s. Keine automatische Absenkung.

Die neue Diagnostik behält nur Zähler/Instant-Werte. Sie protokolliert drei
Startwerte je Verbraucherstufe und den ersten geordneten Übergabedruck;
keine weitere Bildqueue, kein zusätzlicher Thread, kein dauerhaftes Bildlog.
Beim ersten `Full`:15 veröffentlichte,14 entnommene Bilder; das ungelesene
Bild wartet189523µs, letzte Entnahme321205µs zuvor. Die aktuelle Erwerbung
dauert186449µs, die bisher längste240896µs, jeweils einschließlich SDK-Warten
und Kopie. Es wird kein ungelesenes Originalbild ersetzt (`replaced=0`).

| Startstichprobe | 1 | 2 | 3 |
| --- | ---: | ---: | ---: |
| Konvertierung µs | 82227 | 75535 | 108339 |
| Originalkopie von je1382400 Bytes µs | 1473 | 1243 | 2240 |
| Encoder-Input-Aufruf µs | 33360 | 147296 | 40098 |

Encoderstichprobe1 gehört zum verworfenen Vorbereitungsbild,2/3 zu echten
Quellbildern. Das sind Wandzeiten inklusive Scheduling/ARM64-Übersetzung,
keine isolierten CPU-Kosten. `since_picture` enthält Aufruferarbeit und
zwischenzeitliches Polling. Auf diesem Fehlerpfad wurde kein
`stream-cost-failure`-Aggregat ausgegeben; das Maximum aller14 Konvertierungen
ist daher nicht belegt. Die frühen Werte zeigen teure Konvertierung und
Encoderaufrufe, isolieren aber nicht den exakten späteren Verursacher des
Rückstands. Es ist der eine geordnete Owner-Platz, nicht der getrennte
16-Frame-Präsentations-/Encoderpuffer. Queue-, Fence-, Alters-, Lookahead-,
Hold-, Farb-/Alpha- und Joingrenzen bleiben unverändert.

Regulärer gemeinsamer Host-Stopp erhält Android als `partial` mit5,096513s,
3 Segmenten/270119 Medienbytes. Windows ist mit17,879055s,9 Segmenten und
234089 Bytes vollständig. Android enthält19 Präsentationen aus14 neuen
Erwerbungen und5 Holds. Gegenüber442 ändern sich Orientierung und AVD-RAM;
die längere gesicherte Dauer belegt keine kontrollierte Leistungsverbesserung.
Keine neue Netzwerkübertragung, kein neuer Export und kein Pixeldecode444.

Ein unabhängiger MediaBunny-Demux prüft nun sämtliche Felder der166-Byte-
Android-SEI-Fakten: Version/Flags, Identität, Consentrevision, Ordinal,
unveränderter Anker, opaque Image-PTS, Fence-CLOCK_MONOTONIC, Bracket-/Alters-
grenzen, exakte Projektion, Dauern, monotone Erwerbungen und unveränderte
Erwerbungsfakten bei Holds. Bestehende442-Präfixe:2 Segmente/11 Präsentationen,
10 Erwerbungen/1 Hold; neuer444-Präfix:3/19,14/5. Alle bestehen, ohne Medien-
änderung. Dies beweist weder Belichtungszeit noch Raum-/Spuralignment;
`timelineAligned`/`retirementAllowed` werden daraus nicht freigegeben.

Belege: `work/task155-turn444-runtime-audit.json`,
`work/task155-turn444-r3-android-inventory-after-stop.json`,
`work/task155-turn444-android-facts-current444.json` und
`work/task155-turn444-android-facts-prior442.json`. Alle47 Android-Originale,
10 Exporte und7 Raumzugänge remote bytegeprüft. Alte104 lokale Originale und
48 Exporte bleiben unverändert. Eigene Apps/Quelle/AVD/Weiterleitung/
Koordinator sind beendet, IME unverändert. Der2-GiB-Vorlauf mit LocalTake-ANR,
SystemUI-ANRs auch bei4 GiB und der R2-Start-Timeout bleiben Negativbelege.
Fortsetzung: Verbraucherpfad anhand dieser begrenzten Kosten weiter
untersuchen, gezielt verbessern und einen vollständigen normalen Take prüfen;
keine AVD-, Bildraten-, Hardware- oder Thermikfreigabe. Frühere Abschnitte folgen
als historische Nachweise.


## Normaler A3-Lauf und geretteter Teilbestand, TASK-0155 /442

Am 15.11.2026 wurde der unveränderte normale A3-Client aus439 auf dem eigenen
API36-x86_64-AVD mit ARM64-Übersetzung geprüft, gemeinsam mit dem normalen
Windows-B4-Host aus440. Ausdrückliche Systemauswahl, separate SDR-/Zeit-/
Originalfreigabe, Kamera/Mikrofon und Screen-Live aus. Kein physischer
Geräte-, Hardwarecodec-, Bildraten- oder Dauerlastnachweis.

Zwei normale Vorbereitungen mit dem gewählten1080p-Profil/20Mbit/s scheitern
ohne Medien, zunächst bei720×1280, dann bei1280×720. Die separate SDK-Diagnose
kompiliert die unveränderte produktive `VideoEncoder.java` ohne Medienquelle:
Beide tatsächlich verfügbaren Software-AVC-Encoder melden je16..2048 für
Breite/Höhe, beide Geometrien unterstützt, aber höchstens12Mbit/s und CBR.
Der exakte20Mbit/s-Aufruf scheitert in beiden Lagen mit „Exact AVC profile
unavailable“;1280×720/8Mbit/s öffnet und schließt `c2.android.avc.encoder`.
Die vorher gelesene Vendor-XML beschreibt andere Grenzen und ist hierfür kein
Laufzeitbeleg. Der normale JNI-/UI-Fehler bleibt zu allgemein; eine verständliche
Profilablehnung ist noch umzusetzen. Kein stiller Qualitätsfallback.

Der dritte normale Take verwendet ausdrücklich720p/8Mbit/s und1280×720.
Android liefert echte qualifizierte SDK-Bilder, endet aber mit `Error::Full`
im **einen geordneten Bildübergabeplatz** des Screen-Owners, bevor ein ungelesenes
Bild ersetzt würde. Dies ist nicht der16-Frame-/16-MiB-Präsentationspuffer.
Erste zugelassene Bildaltermessung88,1051ms, fester Anker bestätigt; das ist
keine Ende-zu-Ende-Latenzmessung. Der genaue Verbraucher-/Verarbeitungskostenanteil
am Druck ist noch nicht gemessen. Grenzen, Farb-/Alpha-/Zeitqualifikation,
Lookahead und Holdpolitik wurden nicht verändert.

Regulärer Host-Stopp erhält2 Android-Segmente mit2,473780s/150164 Medienbytes
als `partial`, während Windows18 Segmente mit37,418162s/380945 Bytes vollständig
sichert. Der echte Datenkanal überträgt9 Android-Dateien/153663 Bytes; alle
Quell-/Zielhashes und beide Quittungen stimmen überein, jeweils `complete:false`.
Die zwei früheren Fehlerbestände bleiben bytegleich erhalten.

Normaler Android-Aufnahmeexport und normaler Windows-Sitzungsexport sind geprüft:
Der Android-Export ist bytegleich zum Android-Paket im Sitzungsexport. Letzterer
enthält das Zweier-Roster, Windows vollständig, Android ausdrücklich unvollständig,
zwei MP4s und30 bytegleiche Metadatendateien. Unabhängiger Demux bestätigt alle
155 Bildpakete samt Zeitstempeln, Dauern, Keyflags und plattformspezifischen
Herkunfts-UUIDs; Edge157.0.4341.46 dekodiert alle155 in1280×720. Nur kleine
Pixelstichproben-Hashes bleiben erhalten. Die166-Byte-Quellfakten wurden in diesem
Auditor nicht feldweise erneut geprüft. `timelineAligned:false` und
`retirementAllowed:false`; die15-Sekunden-Uhrprojektion ordnet6 Segmente zu und
weist14 außerhalb ihres Fensters aus.

Der erste Einzelauswahlversuch des eigenen Android-Appfensters über den
Systemdialog liefert keine übernommene Quelle. Die genaue Ursache ist nicht
geklärt; der spätere Ganzbildschirmfall belegt diese Auswahl nicht. Die schon
in439 behobene Picker-/Häkchenfolge wurde nicht erneut als Fehler ausgegeben.
Beim Booten wurde ein SystemUI-ANR einmal mit Warten beantwortet; kein daraus
abgeleiteter LocalTake-ANR. Der A3-Kaltstart benötigte7968ms.

Alle22 Android- und82 Host-Originaldateien sowie zehn direkte Exportdateien
bleiben erhalten, ebenso fünf alte und ein neuer Raumzugang. Nach verschwundener
Projektion, Dienst und Screen-Owner wurde die normale Android-App gezielt beendet;
kein normaler Exit0 behauptet. Ursprüngliche Tastatur und Rotation exakt
wiederhergestellt, nur die eigene Eingabehilfe deinstalliert und eigene
ADB-Weiterleitung sowie Diagnose-Dex entfernt. Eigener AVD beendet, Nutzerdaten
erhalten; gemeinsame ADB und fremde Prozesse unberührt. Windows-App, eigene
synthetische Quelle und Decoder-Browser enden tatsächlich mit Exit0. Eigener
Koordinator, temporäres Browserprofil und unbenötigte kleine Hilfsbinaries bereinigt.

Belege: `work/task155-turn442-codec-diagnostic-result.json`,
`work/task155-turn442-network-transfer-audit.json`,
`work/task155-turn442-export-output-audit.json`,
`work/task155-turn442-pixel-decode-result.json` und
`work/task155-turn442-checkpoint.json`. Vollständige normale Android-Originale
bleiben offen. Nächster Schritt: begrenzte Diagnose der ersten geordneten
Übergabeüberlastung und genaue Profilfehlerweitergabe; keine Zulassungsgrenze
lockern und keine erfolgreiche Gesamtaufnahme aus dem geretteten Präfix ableiten.

## Historischer Stand 383

Stand /383: Die normale Android-Oberfläche bindet Originalaufnahme, getrennte sichtbare SDR-/Fertigstellungszeitbestätigung, tatsächliche Vorschaupause und den einmaligen Recorderchannel an den Raum. Native Joins und Java-Registry-/Dienstfreigabe bleiben getrennte Abschlussbarrieren; Lifecycle widerruft die Auswahl. Die folgenden Pixel-, Zeit-, Präsentations- und Speicherverträge bleiben erhalten. Screen-Liveversand und reale Geräteabnahme sind noch offen. [UI, Freigaben und Abschluss](android-screen-ui.md).

## Historischer Stand 382

Stand /382: Der private Originalpfad wird jetzt durch einen eigenen Produzenten im vorhandenen Recorder bedient. Einmalige Channel-Freigabe, tatsächlicher SDK-/Produzenten-Join und genau ein gehaltener asynchroner Joinauftrag; Abbruch erfasst auch den neuesten noch nicht beobachteten Quellenwert. Die folgenden Pixel-/Zeit-/SEI-Verträge bleiben erhalten. [Recorder und Abschlussbarrieren](android-screen-recorder.md). Normale Android-UI weiterhin lokale Vorschau.

## Historischer Stand 381


TASK-0155 /381, 13.11.2026. Der private Pfad verbindet den bestehenden qualifizierten Screenbesitzer mit dem normalen mehrspurigen Take, Video-/Store-Workern und dem hashgeprüften Archiv. Die normale Android-Oberfläche bietet weiterhin lokale Vorschau. Raum-/Recorder-/Liveakteur und die sichtbare Originalfreigabe sind noch anzubinden.

## Freigabe und geplanter Start

Originals benötigt eine einmalige ausdrückliche Freigabe für Originalaufnahme, gelieferten SDR-Puffer und die Fertigstellungszeit des Bildpuffers. Eine positive Revisionsnummer bindet diese Freigabe an genau diesen Take und das unveränderte Ausgabeprofil. Eine Vorschau- oder Livefreigabe ersetzt sie nicht. Eine mögliche HDR-Umsetzung vor dem ImageReader bleibt unbekannt; der Pfad bezeichnet keine Belichtungs- oder ursprüngliche Inhaltszeit.

Input::android_screen_originals prüft PreparedTake, Raumursprung, Profil und Revision vor dem Reservieren genau einer geordneten Consumer-Lease. Reservieren startet die SDK-Aufnahme noch nicht. Source::start bindet genau denselben Originals-Besitzer und StartedTake. Erst Originals::next aktiviert über die bestehende Consumer-Condvar den SDK-Pfad am oder nach dem geplanten lokalen Start. Eine frühere Aufruferfrist liefert nur None; Stop, Fehler oder Freigabe wecken das Warten. Kein zusätzlicher Worker oder losgelöster Timer. Alte sofort aktive Vorschau-/Stream-Verbraucher behalten ihren Ablauf.

## Bilder und Abschluss

Pro neuem qualifizierten Bild entsteht eine begrenzte NV12-Kopie aus dem wiederverwendeten Konverterpuffer; Präsentations-Holds teilen dieselbe unveränderliche Arc. BGRA bleibt beim vorhandenen Reader-/Owner-Ablauf. Profilgrenzen, exaktes sRGB, vollständiges Alpha, fester Uhranker und steigende Bild-/Fence-/Raumzeitfolge werden weiterhin verlangt. Die Ausgabe verwendet BT.709, begrenzten Bereich und zentriertes Chroma. Die 30-fps-Profilangabe ist eine Obergrenze, kein Nachweis einer Capture-Kadenz.

Delivery akzeptiert nur eine offene Bildquelle, zusammenhängende Präsentationsintervalle von höchstens 500 ms und 100 ms Vorlauf. Der Produzent muss diese Frist bedienen und durch das bestätigte Ende plus Vorlauf weiter verbrauchen. Statische Holds behalten die ursprüngliche Quellsequenz, Bilddaten und rohen Zeitfakten. Ein neues Bild beginnt mit seinem gemessenen Mittelpunkt in Mikrosekunden. Unbekannte Zwischenbilder oder Zeitlücken werden nicht als gemessene Capture-Frames ausgegeben. Zu später Stop, rückläufige Zeit, Quellwechsel und Druck sind terminal.

Source::present nutzt die bestehende Grenze von 16 Frames und 16 MiB; auch ein geteilter Hold wird vollständig angerechnet. Der Video-Worker nutzt den ausdrücklichen Android-Screenmodus und bestätigt tatsächliche SPS-Farbe, Geometrie und Chroma. Die erste und jeweils erforderliche Segmentgrenze fordert ein Schlüsselbild an. Android beschreibt dies als zeitnahe Anforderung, nicht als Zusicherung für das unmittelbar folgende Bild. Deshalb prüft der Mux das tatsächliche Schlüsselbild am zugehörigen Ausgabe-Paket; eine fehlende Bestätigung wird zum Fehler. [Android MediaCodec](https://developer.android.com/reference/android/media/MediaCodec#PARAMETER_KEY_REQUEST_SYNC_FRAME).

Nach dem letzten Präsentationsintervall muss der Produzent seine Consumer-Lease schließen und die tatsächliche fehlerfreie Pause/Drain- oder Owner-Endbestätigung abwarten. Source::finish verlangt dieselbe Startidentität, Quell-Lease, Revision und exakte Endzeit. Erst dann geht Stop an den vorhandenen Writer. Der Take wartet weiterhin auf seine Video-/Store-Worker. Ein Timeout, fehlgeschlagenes natives Pausieren oder Join-Fehler bestätigt keinen erfolgreichen Abschluss; ein schon geschriebener Präfix bleibt als Teilbestand erhalten.

## Binäre Quellfakten

Jedes AVC-Zugriffspaket erhält user_data_unregistered vor VCL; vorhandene AUD/SEI bleiben davor erhalten. SPS und Bild-Slices werden nicht umgeschrieben. UUID f0e03c3d-9abd-4e73-8f37-155071000003, Version 1. Der Nutzinhalt umfasst genau 166 Bytes einschließlich UUID; Ganzzahlen sind Big Endian. Das interne Take-Token bleibt ausschließlich im laufenden Prozess. Der öffentliche recording_id steht im Metadatum.

| Bytebereich, Ende exklusiv | Inhalt | Typ |
| --- | --- | --- |
| 0–16 | Format-UUID | 16 Bytes |
| 16–17 / 17–18 | Version / Hold-Flag 0 oder 1 | u8 / u8 |
| 18–26 / 26–34 | Quellsequenz / Freigaberevision | u64 / u64 |
| 34–50 | öffentliche Aufnahme-ID | UUID |
| 50–58 / 58–66 | rohe Image-Zeit / Fence-Signal | i64 ns / i64 ns |
| 66–74 | Anker CLOCK_MONOTONIC | i64 ns |
| 74–82 / 82–90 | Anker vor/nach, relativ zum Raumursprung | i64 ns / i64 ns |
| 90–98 | beobachtetes CLOCK_MONOTONIC | i64 ns |
| 98–106 / 106–114 | Beobachtung vor/nach, relativ zum Raumursprung | i64 ns / i64 ns |
| 114–122 / 122–130 / 130–138 | untere Grenze / fester Mittelpunkt / obere Grenze | u64 ns |
| 138–146 / 146–150 | Präsentationsbeginn / Dauer | u64 µs / u32 µs |
| 150–154 / 154–158 | Quell-API / exakter Dataspace | u32 / i32 |
| 158–162 / 162–166 | Breite / Höhe | u32 / u32 |

Rohe Nanosekunden über 2^53 bleiben so exakt, ohne JSON-Gleitkommazahlen. Image-PTS wird nicht mit CLOCK_MONOTONIC korreliert. Der feste Raum-Mittelpunkt wird für die Präsentation nach Mikrosekunden abgerundet; Originalfakten und Unsicherheitsgrenzen bleiben separat erhalten. Holds verschieben nur die Präsentation.

## Prüfgrenze

Die neuen portablen Tests führen echten Reader, Owner, Konverter, Take-/Video-/Store-Worker und Archiv mit synthetischen SDK-, Uhr- und Codec-Rändern aus. Das synthetische AVC enthält keine abspielbaren Bild-Slices. Es bestätigt Speicher-/Lebensdauer-/Metadatenverträge, keine tatsächliche Android-Projektion, Hardwarecodec-Kompatibilität oder UHD-/Dauerlast. Die separaten normalen ARM64-APK-, SDK-/JNI- und Paketnachweise stehen im Checkpoint work/task155-turn381-checkpoint.json. Geräteprüfung, normale UI-/Raumanbindung, native Web-Mischsitzungen und tatsächliche Release-/Archivabnahme bleiben offen.
