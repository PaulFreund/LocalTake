# Native Clients: Umsetzung und Parität

## Vierer-Test: Browser vor nativer Raumfrist vorbereiten (452, 15.11.2026)

Der Vierer-Runner bereitet jetzt alle drei frischen Webbrowser und ihre tatsächlichen synthetischen Originalquellen vor, bevor er den nativen Actor startet. Zuvor verbrauchten die nacheinander ausgeführten Browserstarts und Quellenproben bereits die native 70-Sekunden-Frist für web-ready.json. Im negativen Lauf 451/A1 wurde der Debug-Zugang des dritten Browsers erst 66,35 Sekunden nach der Einladung geschrieben. Die historischen Zeitstempel belegen die knappe Restfrist; der damals fehlende konkrete Medienzustand und die beiden Browser-Schlussfristen bleiben mangels zeitnaher Zustandsaufnahme ungeklärt. Keine rückwirkende Produktfehlerzuordnung.

Ein kontrollierter Lauf verzögert ausschließlich den dritten Browserstart zusätzlich um gemessene 80,03 Sekunden. Alle Quellen sind vor nativer Erstellung bereit; Medienbereitschaft folgt 15,76 Sekunden nach dem nativen Start beziehungsweise 12,51 Sekunden nach beobachteter Einladung. Der Webmarker entsteht nach 12,61 Sekunden. Native 70-Sekunden- und Web-Medienfrist 45 Sekunden sowie sämtliche Medien-/Rollenprüfungen bleiben unverändert. 24 dauerhaft gespeicherte Startgrenzen, vier Teilnehmer und sechs Verbindungen; Aufnahme-Neuaufbau erhält denselben Take, drei getrennte Teiltransfer-Neuaufbauten erhalten die jeweils fünf anderen Verbindungen. Je sieben tatsächlich vorhandene Dateien wiederverwendet, je genau eine dauerhafte Abschlussbestätigung und bytegleicher Empfang. Vier vollständige Pakete, sechs unabhängig decodierte Medien, wiederholter Kernexport bytegleich. Native Anwendung und drei Browser tatsächlicher Exit 0, keine erzwungene Beendigung oder Bereinigungsfehler.

Nur Testablauf und Diagnostik geändert, keine Produkt-/Rustquellen oder Builds. Dies ist Kernintegration mit headless Edge und synthetischen Quellen, keine neue normale UI-Raum-, Mac-/Android-, Geräte- oder Dauerlastabnahme. PRIDE bleibt über Ivy und SSH unerreichbar; keine Remoteausführung. Die bisherige beantwortete Frage 885 bleibt geschlossen, iOS gemäß 858 zurückgestellt. Belege: work/task155-turn452-{runtime-audit,historical-timing,process-audit}.json; Fortsetzung: work/task155-turn452-checkpoint.json. Frühere Originale, Profile, Exporte und Kandidaten erhalten; keine Anhänge oder Lieferung.

## Normaler Windows-Sitzungsexport 451 (15.11.2026)

Zusätzlich zur unten beschriebenen Kernintegration wurde derselbe neue Viererteilnehmerbestand im unveränderten normalen Windows-B5-Client geprüft. Isolierte Kopie: 323 synthetische Quelldateien mit 21747845 Bytes und drei Profildateien; nur die Ablagewahl der Profilkopie angepasst. Zielordner und gespeicherte Sitzung über die Oberfläche gewählt, normalen Sitzungsexport ausgelöst. Die Oberfläche bestätigt vier vollständige Teilnehmer, sechs Medien mit 21590347 Bytes und 149 Teilnehmermetadatendateien.

Alle 166 kanonischen Dateien sind in Namen, Größe und SHA-256 identisch zum vollständig decodierten Export der Kernintegration. Keine Duplikate oder temporären Reste. Kopierte Quelle und Profil behalten auch ihre exakten Änderungszeiten; ursprünglicher 326-Dateien-Bestand mit Profil bleibt unverändert. Regulärer Fensterschluss mit Alt+F4, tatsächlicher Exit 0; eigener Monitor beendet. Kein weiterer Pixeldecode und kein Wiederholungsexport über die normale Oberfläche in diesem Zusatzlauf. Gemeinsame Schnitt-Timeline, Driftkorrektur und Originalfreigabe bleiben ausdrücklich unbestätigt. Keine Quellenfreigabe, laufender Koordinator oder neue physische Medienquelle.

Beleg: work/task155-turn451-ui-verification.json. Zusammen mit work/task155-turn451-runtime-audit.json ergänzt dies die Windows-/Web-Abnahme. Der erste Bereitschaftsfehler bleibt offen; aktuelle Mac-/Android- und weitere gemischte Abnahme sowie längere Lastnachweise bleiben Todo. Keine Anhänge oder Lieferung.

## Viererteilnehmer-Originale und längere Kernaufnahme, TASK-0155 /451

Der aktuelle Windows-Kernaktor arbeitet mit drei Produktions-Webclients in getrennten headless Edge-157-Profilen, eigenen synthetischen Kamera-/Audio-/Screenquellen und einem bewachten eigenen HWND. Im Viererraum bestehen sechs Peerpaare. Nach einem gezielten Neuaufbau während der Aufnahme werden weitere 30067 ms beobachtet: sechs Messpunkte, jeweils zehn fortschreitende Video- und fünf Audiopfade. Alle sechs Verbindungen und die Aufnahmeidentität bleiben erhalten. Gesamte Aufnahme etwa 37 Sekunden; dies ist keine Dauerlastqualifikation.

Danach hält jeder der drei Webgäste seinen tatsächlichen Teiltransfer nach einem bestätigten Segment an. Nacheinander wird nur dessen RTC-Verbindung zum nativen Host neu aufgebaut; die fünf anderen bleiben erhalten. Je zehn bereits vorhandene Dateien werden wiederverwendet. Jeder Transfer endet mit genau einer dauerhaften Abschlussbestätigung und bytegleichem Empfang. Die Web-Rohdaten werden erst nach der Bestätigung zurückgenommen, der Katalog bleibt bestehen. Das eigene native Original bleibt über alle Unterbrechungen und Exporte unverändert.

Der normale Kernexport enthält vier vollständige Teilnehmerpakete und sechs Medien mit 21590347 Bytes sowie 149 Teilnehmermetadatendateien. Unabhängige Webprüfung bestätigt Hashes, vier H.264-Videos mit 1193 Bildern samt Dimensionen, synthetischen Pixeln, Reihenfolge und Dauer sowie zwei Float-PCM-Dateien mit zusammen 3573160 Samples je Kanalzählung, gültigen endlichen Pegeln und nichtstillem Signal. Wiederholter Export bytegleich. Der native Actor samt Medienbesitzern und eigenem Fenster ist vor dem erneuten Archivöffnen beendet. Testanwendung und drei Browser tatsächlicher Exit 0; elf Integrationsstufen und die abschließende Prozessprüfung bestehen.

Der vorausgehende erste Versuch scheiterte vor der Aufnahme am bestehenden web-ready-Marker (nativer Testexit 101); zwei reguläre Browser-Schlussfristen wurden überschritten. Alle eigenen Prozesse später beendet. Für den zweiten Versuch wurden Zustandsbelege im Test/Runner ergänzt und eine begrenzte Bereinigung über den ursprünglich gehaltenen Browserprozess vorgesehen. Anwendungscode, Fristen und Erfolgskriterien bleiben unverändert. Der erfolgreiche zweite Versuch ist kein Nachweis einer Reparatur des ersten Fehlers. Dessen Bereitschaftsursache bleibt offen; die erste Negativevidenz bleibt erhalten. Aktueller Diagnose-Unitbuild mit Rust 1.99.1 ohne Zusatzfeatures erfolgreich, 13 Unitwarnungen, alle 1653 Testnamen erhalten. Keine vollständige Suite und kein neuer normaler Produktbuild.

Diese Prüfung verwendet den echten Kern-/Medien-/RTC-/Originalpfad über die vorhandene explizite Testeintrittsstelle. Normale Windows-/Mac-Oberflächen, aktuelle Android-/Mac-Sitzungen, physische Geräte, WAN/TURN und UHD sind damit nicht zusätzlich abgenommen. PRIDE ist über Ivy aktuell nicht verbunden und der direkte SSH-Zugang antwortet nicht; keine Remoteoperation oder Berechtigungsänderung. Die beantwortete Mac-Frage 885 wird nicht erneut gestellt. iOS bleibt gemäß Nutzerkommentar 858 zurückgestellt; übrige native und gemischte Abnahme sowie die Bereitschaftsursache bleiben Todo. Installation/Lieferung 831 nach vollständiger nativer Abnahme.

Belege: work/task155-turn451-{a1-negative,runtime-audit}.json, work/task155-turn451-{checkpoint,verification}.json. Vorherige Originale, Profile, Exporte und normale Kandidaten erhalten; keine Anhänge oder Veröffentlichung. Verbleibende Arbeit und Nacharbeit benötigen keinen flüchtigen Browser-/Toolzustand.

## Prüfstand 450: Mac-Fenster und Windows-Export nach Prozessabbruch (15.11.2026)

Nutzerantwort 888 auf Frage 885 wurde während der Arbeit verarbeitet. PRIDE ist wieder auf der Konsole angemeldet; das Sperrkennzeichen ist nicht gesetzt, Accessibility bleibt bereits freigegeben. Der aktuelle normale Mac-ARM64-Kandidat aus 448 startet mit frischem Profil im Vordergrund. Das Hauptfenster enthält die aktiven Erstellen-/Beitreten-Schaltflächen. Schließen über den tatsächlichen AXCloseButton, anschließend erneuter normaler Start mit demselben Profil und zweites Schließen über diesen Knopf: beide Anwendungen und ihre Wachhalteprozesse enden tatsächlich mit Exit 0. Keine NSRunningApplication-Beenden-Ersatzhandlung, kein Force-Quit. Alle sechs eigenen App-/Monitor-/Wachhalteprozesse sind danach beendet. Vier Dateien der bisherigen Mac-Profile und das aktuelle signierte Binary bleiben bytegleich. Dies ergänzt die Fensterabnahme; aktuelle Raum-, Chat-, Medien-, Transfer- und gemischte Sitzungsabnahme ist damit noch nicht erbracht. Keine Quellenfreigabe, echten Sensoren oder TCC-/Zertifikatänderungen.

Windows-B5 verwendet eine neue Kopie der synthetischen Sitzung aus 445: 167 Originaldateien, drei Profildateien; nur der Ablagepfad der Profilkopie wurde angepasst. Ein begrenzter eigener Dateisystembeobachter hält den vorab geprüften Prozesshandle und beendet genau diesen normalen Client beim Renamed-Ereignis des veröffentlichten Exportrosters session.json. Tatsächlicher, absichtlich gesetzter Exitcode 5456. Zwischenstand: ein kanonisches Roster mit 360 Bytes; kein abschließendes Sitzungsmanifest und keine temporäre Datei. Kein Probe-Feature oder instrumentierter Produktbuild.

Ein normaler Neustart mit demselben Profil und erneute Wahl desselben Exportziels vervollständigt den Export. Die Oberfläche bestätigt zwei vollständige Teilnehmer, zwei MP4 mit zusammen 3328489 Medienbytes und 72 Teilnehmermetadatendateien. Alle 80 Ausgabedateien entsprechen bytegleich dem in 446 decodierten Export. Das bereits veröffentlichte Roster behält Namen, Bytes, SHA-256 und exakte Änderungszeit; 79 fehlende Dateien werden ergänzt. Keine Duplikate oder temporären Restdateien. Kein neuer Pixeldecode oder zusätzlicher Wiederholungsexport in 450. Der neu gestartete Client schließt regulär mit tatsächlichem Exit 0. Originale und Profile einschließlich der Kopien aus 449 bleiben erhalten.

Der Abbruch liegt nach Veröffentlichung des Rosterpfads und vor einem bestätigten Medienpaket. Dies ist kein Nachweis für jeden Schreibzeitpunkt, Stromausfall, Gerätefehler oder unterbrochenen Netzwerktransfer. Produkt- und Testquellen bleiben unverändert; keine neuen Builds oder Plattform-Suites. Die frühere 449-Zielkonkurrenz und Exportwiederholung bleiben eigenständige Belege. Gesamtauftrag weiterhin Todo: aktuelle Mac-Raum-/Medien- und gemischte Sitzungen, weitere Transferunterbrechungen sowie reale Edge-/Geräte-/Thermiknachweise offen. iOS gemäß 858 zurückgestellt; Installation/Lieferung 831 erst nach vollständiger nativer Abnahme.

Belege: work/task155-turn450-{partial,resume}-verification.json, work/task155-turn450-mac-runtime-audit.json, work/task155-turn450-{checkpoint,verification}.json. Alle eigenen Prozesse beendet; Fortsetzung und Nacharbeit benötigen keinen flüchtigen Tool-/Browser-/REPL-Zustand. Keine Anhänge oder Veröffentlichung.

## Sitzungsexport nach Zielsperre und Neustart, TASK-0155 /449

Der unveränderte normale Windows-B5-Client aus 445 wurde mit einer isolierten,
bytegleichen Kopie der synthetischen Zweier-Sitzung geprüft: 167 Quelldateien,
3420814 Bytes. Drei Profildateien kopiert, nur die Ablagewahl auf die Kopie
umgestellt. Die bestehenden Originale, Profile und früheren Exporte bleiben
erhalten. Dafür waren kein Koordinator, Android-Start oder neue Aufnahme nötig.

Eine eigene begrenzte Dateisperre auf export.lock des zweiten Teilnehmerpakets
unterbricht den normalen Sitzungsexport nach dem ersten vollständigen Paket.
Die Oberfläche meldet „Sitzungsexport nicht bestätigt“ und den Nutzungskonflikt.
Der Zielordner enthält 40 bestätigte Dateien mit 692684 Bytes; zweites
Teilnehmerpaket und session-export.json fehlen. Alle vorhandenen Dateien sind
bytegleich zum entsprechenden Teil des vollständig geprüften 446-Exports.
Ein falscher Sitzungsabschluss wird nicht veröffentlicht.

Nach regulärem Schließen (tatsächlich Exit 0), Freigabe ausschließlich der eigenen
Zielsperre und Neustart mit demselben isolierten Profil: dieselbe Sitzung und
derselbe Zielordner werden gewählt. Der normale Export ergänzt 40 Dateien auf 80.
Die vorhandenen 40 behalten Bytes, Hashes und Nanosekunden-Änderungszeiten.
Die Oberfläche bestätigt zwei vollständige Teilnehmer, zwei MP4s mit 3328489
Medienbytes und 72 Teilnehmermetadatendateien. Alle 80 Ergebnisdateien sind
bytegleich zum unabhängig geprüften 446-Gesamtexport. Die erneute Wiederholung
im selben Ordner behält sämtliche 80 Namen, Bytes, Hashes und Änderungszeiten;
keine Duplikate. sourceComplete=true, rosterVerified=true; timelineAligned=false
und retirementAllowed=false bleiben erhalten.

Dieser Lauf prüft den kontrollierten Ziel-Nutzungskonflikt, regulären Neustart
und sicheren erneuten Export. Prozessabbruch während Schreib-I/O, Stromausfall,
abgebrochene Netzwerktransfers und längere Mischsitzungen bleiben getrennte
Prüfungen. Kein neuer Pixeldecode: Die Zuordnung zum 518-Bilder-Nachweis aus 446
beruht auf der Bytegleichheit aller Ergebnisdateien. Keine neue Hardware-,
Thermik-, Android- oder Mac-Abnahme. Die Mac-Entsperrfrage 885 bleibt offen.

Die erste UIA-Textabfrage nach der Wiederholung zeigte noch den laufenden
Zustand; die Prüfhilfe lehnte diesen Beleg ab. Eine frische Abfrage bestätigt
denselben inzwischen abgeschlossenen Vorgang. Beide Beobachtungen bleiben
erhalten; dafür wurde kein zusätzlicher Export gestartet.

Beide normalen Clientläufe tatsächlich Exit 0; eigene Monitore und Zielsperre
beendet. Produkt- und Testquellen unverändert, keine Builds oder erneut
ausgeführten Rust-Suiten. Fortsetzung: work/task155-turn449-checkpoint.json;
Prüfung: work/task155-turn449-verification.json. Teilstand, Neustart und
Wiederholung: work/task155-turn449-{partial,resume,repeat}-verification.json.
Keine Anhänge, Installation oder Veröffentlichung; Gesamtauftrag weiter Todo.


## Mac-Neubuild und ergänzte Live-Testplanung, TASK-0155 /448

Auf PRIDE tatsächlich für macOS ARM64 gebaut: Rust 1.99.1,
Xcode/SDK 27.2, offline/locked, zwei Buildjobs, Defaultfeatures ohne
Probe-Features. Normaler Client B1 und beide Unit-Builds haben Exitcode 0.
Der rohe normale Kandidat hat 122863920 Bytes und SHA-256
9ea7704e2ca1bfef6c5d6cfc6137b820153e73f363e3c01f8e38b3860ea44c23.
Ein eigenes Entwicklungsbundle wurde ausschließlich ad hoc signiert und
mit codesign --verify --deep --strict geprüft; keine Installation oder
Änderung an Zertifikaten, Identitäten oder TCC.

Der erste Mac-Owner-Lauf B1 endet vollständig mit 48/53 erfolgreichen Fällen
und Exitcode 101. Fünf Idle-/Live-only-Fälle treffen ihre Fünfsekunden-Waits.
Der Fehllauf samt Binary, Quellen und Logs bleibt erhalten. Diese Fälle
verwenden noch feste frühe Fake-SDK-Fertigstellungszeitpunkte. Drei reine
Testdateien wählen nun die nächste noch unbenutzte Bildnummer so, dass die
Fertigstellung mindestens 1000 ms nach der tatsächlichen Bereitschaft liegt.
Die feste Zeitbasis und 250000-µs-Bildabstände bleiben; das vor Aktivierung
gepufferte Bild wird nicht zeitlich umgeschrieben. Ein Live-only-Fall enthält
ausdrücklich 1300 ms Verzögerung vor Aktivierung. Alle102 bisherigen
Assertion-Ausdrücke erhalten (textuelle Reviewhilfe), ebenso die produktive
250-ms-Spätstartgrenze und fünfsekündige Test-Waits. Keine Produktänderung.

Mit diesen Testquellen bestehen auf dem Mac fünf gezielte Fälle und danach
sechs vollständige Gruppen: 53 Owner, 13 LiveCamera, 12 Mac-Kamerauhr,
8 Mac-Kamerafarbe, 6 Mac-Kameraoriginale und 5 Sitzungsabschluss. Das sind
97 verschiedene Gruppenfälle; die fünf gezielten Fälle sind darin enthalten.
Alle1580 Mac-Testnamen aus B1 unverändert enthalten. Windows/MSVC besteht
dieselben fünf gezielten Fälle und beide betroffenen Gruppen mit53+13 Fällen;
alle1653 Testnamen aus447 erhalten. Keine vollständige1580er-/1653er-Suite,
keine neue physische Kamera-/Mikrofon-, Edge-, CPU- oder Thermikabnahme.
Der normale Mac-B1-Kandidat bleibt aktuell, da B2 ausschließlich cfg(test)
ändert. Windows-B5 und Android-A6 aus445 bleiben bytegleich.

Der normale Mac-Client startet mit frischem Profil, erzeugt native Fenster
und läuft in der Ereignisschleife. Die Konsole ist jedoch nachweislich
gesperrt (CGSSessionScreenIsLocked=true am15.11.2026,14:39 UTC).
Accessibility ist bereits freigegeben. UI-Fokus und reguläres Schließen
per Fensterknopf sind daher nicht abgenommen; die erste fehlgeschlagene
UI-Prüfung und Diagnostik bleiben erhalten. Normale Beenden-Anfrage an die
eigene Anwendung: tatsächlicher Exitcode0, ebenso Wachhalteschutz; Monitor,
Buildworker und alle eigenen Testprozesse beendet. Keine Aufnahmeaktion.
Frage885 bittet um Entsperren für die spätere UI-Abnahme, ohne erneute
Accessibility-Freigabe. Vor einem neuen UI-Lauf zuerst den Sperrstatus lesen.

Beide neuen Mac-Quellbestände mit jeweils939 Dateien, der alte434-Bestand
mit806 Dateien, der alte Mac-Kandidat und drei alte Mac-Profildateien
bytegeprüft. Lokal alle1340 Quellenpfade,658 Inventardateieinträge und drei
Profil-/Identitätsdateien erhalten; .env, Cargo.lock und HEAD unverändert.
Historische445-/447-Negativbefunde bleiben offen, soweit ihr genauer
sporadischer Auslöser nicht eindeutig zugeordnet ist. Kein Beleg beliebiger
Laststabilität. Weiter offen: aktuelle Mac-UI-/Raum-/Medienabnahme,
unterbrochene Transfer-/Exportwege und längere Web-/Native-Mischsitzungen.
iOS gemäß858 zurückgestellt, Installation/Lieferung831 nach voller Abnahme.

Fortsetzung: work/task155-turn448-checkpoint.json; Prüfung:
work/task155-turn448-verification.json. Mac-Belege:
work/task155-turn448-mac-{normal-b1-report,unit-b2-report,build-audit,runtime-audit}.json;
Windows: work/task155-turn448-windows-unit-a1-verification.json.
Remote Quell-, Build-, Signatur-, Lauf- und Negativbelege sind dort dauerhaft
mit Pfaden und SHA-256 dokumentiert. Keine Anhänge oder Veröffentlichung.


## Synthetische Owner-Zeitabläufe, TASK-0155 /447

Nur Testquellen geändert. Die synthetischen Original-/Live-Fälle planen den
Start jetzt nach tatsächlich abgeschlossener Codec-/Store-/Reader-Vorbereitung
mit derselben realen SessionClock und einem Zukunftsvorlauf von 1000 ms.
Eine zusätzliche Vorbereitungsverzögerung von 1300 ms macht den früheren
Fehlerfall ausdrücklich prüfbar. Die Fake-SDK-Fertigstellungszeiten werden
vor dem neuen Take passend gesetzt; rohe Bildnummern bleiben opak und die
Abstände von 250000 µs sowie der feste native Clock-Anker bleiben bestehen.
Der Idle-Wiederaufnahmefall prüft außerdem den expliziten Revisionswechsel
vor seinen nachfolgenden Bildern. Keine Frist wird verlängert.

Der ausschließlich unter cfg(test) geladene TestCodec gibt seinen Mutex
vor einer Timeout-Panik frei. Damit bleiben Release-Guard und tatsächlicher
synthetischer Encoder-Destruktor nach dem Fehler benutzbar. Eine neue
Regression prüft diesen Ablauf; eine zweite sendet einen tatsächlich
abgelaufenen Start an den echten Video-Worker und bestätigt dessen Ablehnung.
Die produktive 250-ms-Spätstartgrenze, die fünfsekündigen Test-Waits und
alle bisherigen 282 Assertion-Ausdrücke in den sechs geänderten Dateien
bleiben erhalten. Die textuelle Assertion-Prüfung ist eine Reviewhilfe,
kein vollständiger Rust-AST-Beweis.

A5 baut mit unverändertem Cargo.lock offline/locked und Defaultfeatures
auf Windows/MSVC tatsächlich mit Exit 0. Alle 1651 bisherigen Testnamen
sind im 1653er-Testbinary enthalten. Neun gezielte Fälle sowie anschließend
die vollständigen betroffenen Gruppen bestehen: 53 Owner- und 13
LiveCamera-Tests, insgesamt 66 verschiedene Gruppenfälle. Die gezielten
Fälle sind darin enthalten und werden nicht nochmals als zusätzliche
einzigartige Tests gezählt. Die gesamte 1653er-Suite wurde nicht ausgeführt.

Die Negativbelege bleiben erhalten: A1 endet regulär mit 51/53 Owner-Fällen,
A2 mit 52/53; beide ohne den früheren Prozessabbruch. A1 deckt zwei weitere
früh geplante Vorbereitungspfade auf, A2 einen weiteren Idle-Wiederaufnahmefall.
Eine in A3 neu eingefügte Wartebedingung war selbst zirkulär: Sie wartete
auf das Löschen des alten Live-Fehlers vor Lieferung neuer Bilder; erst der
neue Publisher löscht diesen Status. A3 besteht acht von neun Einzelfällen
und führt deshalb keine Gruppen aus. A4 entfernt diese falsche Wartebedingung,
prüft den Revisionswechsel und behält die Bilder sowie die fünfsekündige
abschließende Bereitschaftsprüfung bei. Zwischen den Läufen wurden die
jeweiligen Abläufe korrigiert, keine unveränderten Versuche bis Grün wiederholt.
Im A4-Gruppenlauf besteht ein weiterer Archivwarte-Timeout im Fall mit
absichtlich blockiertem Live-Encoder (52/53 Owner, alle13 LiveCamera;
alle neun Einzelfälle bestanden). A5 ersetzt dort die enge Metadaten-
Abfrageschleife mit yield_now durch einen 1-ms-Tokio-Timer und ergänzt
Zustandsdiagnostik. Derselbe äußere Fünfsekunden-Timeout und alle Codec-Holds
bleiben bestehen. Der genaue sporadische A4-Auslöser ist nicht eindeutig
zugeordnet; der erfolgreiche A5-Lauf ist keine beliebige Lastgarantie.
Der historische Abbruch aus445
mit 0xC0000409 und der isolierte State-Fehler sind dadurch nicht rückwirkend
bis auf einen eindeutigen Auslöser aufgeklärt.

Produktquellen und normale Windows-B5-/Android-A6-Kandidaten bleiben
unverändert. Kein neuer Produktbuild, Android-/Mac-Lauf, Hardwarecodec-,
physischer Geräte- oder Thermiknachweis. Die Exportbelege aus446 gelten
unverändert weiter. Aktueller Mac-Neubuild über den dokumentierten PRIDE-Weg,
weitere Medien-, Transfer-/Exportunterbrechungen und längere Mischsitzungen
bleiben offen. iOS gemäß858 zurückgestellt, Lieferung831 erst nach voller
nativer Abnahme. Gesamtauftrag weiter Todo und nicht reviewbereit.

Belege: work/task155-turn447-unit-a5-verification.json,
work/task155-turn447-a5-assertion-review.json sowie die A1-/A2-/A3-/A4-Fehllaufprotokolle.
Abschließende Bestands-/Quellenprüfung: work/task155-turn447-verification.json.


## Vollständiger normaler Sitzungsexport, TASK-0155 /446

Den unveränderten normalen Windows-B5-Kandidaten aus445 mit seinem
vorhandenen isolierten Profil regulär gestartet. Ohne Koordinator oder
Android-AVD findet die Oberfläche beide erhaltenen Teilnehmerbestände
und das Sitzungsroster. Normaler Sitzungsexport und anschließender
erneuter Export in denselben eigenen Zielordner bestehen.

| Bestand aus445 | Gespeicherte Maße | Bilder | Dauer | Exportbytes |
| --- | --- | --- | --- | --- |
| Windows-Host | 1280 × 720 | 248 | 64,158215 s | 641170 |
| Android-Gast | 720 × 1280 | 270 | 64,052480 s | 2687319 |

Unabhängiger Mediabunny-Demux vergleicht alle518 kodierten Bilder mit
allen62 Originalsegmenten: Nutzbytes, Key-Status, Zeitstempel, Dauern und
vollständige Quell-SEIs exakt; Decoderkonfiguration einschließlich
SPS/PPS und optionalem colr unverändert. Alle72 bekannten Metadatendateien
und das Roster bytegleich. Interne Sequenzreservierungen und Transferbelege
bleiben gemäß ausgewiesener Exportpolitik in den Originalen erhalten.

Edge157.0.4341.46 dekodiert518 Exportbilder sowie dieselben518 Bilder aus
den62 einzelnen Originalsegmenten bei gespeicherten vollen Maßen.
Zeitstempel, Dauern und sämtliche96×96-RGBA-Stichproben-Hashes stimmen
überein; keine Vollbildartefakte behalten. Dies ist ein lokaler Decodercheck,
kein physischer Android-, Echtzeit-, Hardwarecodec- oder Thermiknachweis.

Die15-s-Uhrprojektion unabhängig nachgerechnet:8 Segmente zugeordnet,
54 außerhalb des Fensters. timelineAligned=false und retirementAllowed=false
bleiben. Keine gemeinsame Schnitt-Timeline oder Quellenfreigabe daraus
abgeleitet. Wiederholter normaler Export lässt alle80 Dateien samt Namen,
Größe, Hash und Änderungszeit unverändert; keine Duplikate. Alle167
Originaldateien und drei Profil-/Identitätsdateien erhalten.

Belege: work/task155-turn446-export-output-audit.json,
work/task155-turn446-pixel-decode-result.json und
work/task155-turn446-reexport-verification.json. Drei falsche Annahmen
der anfänglichen Prüfhilfe (interne JSON-Dateien, AVCC statt strukturiertem
Konfigurationshash, zwingender colr-Atom) sind dokumentiert und korrigiert;
kein Produkt- oder Medienfehler daraus abgeleitet. Keine Produktänderung,
kein neuer Produktbuild und keine erneut ausgeführte Rust-/Java-Suite.
Der bekannte Owner-Gruppentestfehler aus445 bleibt offen. Aktuelle Mac-
Quellen vor weiterer Abnahme neu bauen; weitere Medien-/Unterbrechungs-
und Web-/Native-Mischsitzungen offen, iOS gemäß858 zurückgestellt.
Keine Lieferung oder Veröffentlichung.


## Bytegenauer Konverter und vollständiger AVD-Take, TASK-0155 /445

Der gemeinsame BGRA→NV12-Konverter besucht jetzt gleich große Zeilenpaare
über sichere Slices und berechnet deckende, einfarbige 2×2-Blöcke einmal.
Transfer-LUT, Ganzzahlarithmetik, zentriertes Chroma, Rundung, Geometrie
und vollständige Alpha-Prüfung vor jeder Ausgabeschreiboperation bleiben.
Zwei neue Regressionstests sichern einen aus dem eingefrorenen Altstand
gewonnenen 18×22-Mischblock-Golden und alle 768 Alpha-Position/Fall-Kombinationen.
Keine neue Queue, Bildkopie, Qualitäts-, Zeit- oder Ownership-Regel.

Im isolierten nativen Windows-MSVC-Vergleich der tatsächlichen Produktionsdatei
sind alle 16.777.216 einfarbigen RGB-Werte, vier vollständige 720×1280-Testbilder
und die Alpha-Fehlerfälle bytegleich. Gepaarte, wechselnde Messreihen ergeben
Medianfaktoren 2,68 für Fläche, 1,39 für Rauschen, 1,38 für Mischblöcke und
2,47 für den eigenen AVD-UI-Screenshot. Ein früher Kandidat mit Rauschregression
wurde verworfen; sein Negativbeleg bleibt. Das sind Konverter-Wandzeiten
auf Windows und keine isolierte Leistungs-, Hardware- oder Wärmeaussage
für den gesamten Android-Client.

Normale neue Kandidaten Windows-B5 und ARM64-A6 tatsächlich gebaut:
Defaultfeatures, vorhandener Android-Debugschlüssel, Optimierung3 mit
bestehenden Debug-/Overflow-/Unwind-Eigenschaften. Keine Probe-Features.
Die drei Encoder-Javaklassen sind bytegleich zu A5; die acht SDK-Profilfälle
aus444 wurden in445 nicht erneut ausgeführt. Buildbelege:
`work/task155-turn445-windows-b5-build-proof.json` und `work/task155-turn445-android-a6-build-proof.json`.

Normaler Zweier-Raum auf dem eigenen API36-x86_64-Software-AVD mit ARM64-
Übersetzung, 4 GiB/4 Kerne und ausdrücklich 720p/8 Mbit/s: Android sichert
64,052480s /31 Segmente /2706681 Medienbytes vollständig; Windows-B5
64,158215s /31 Segmente /661020 Bytes. Regulärer gemeinsamer Host-Stopp,
kein Full im beobachteten Lauf. Alle270 neuen Android-Präsentationen
(191 Erwerbungen,79 Holds) bestehen die feldweise166-Byte-Prüfung.
Der normale Datenkanal überträgt67 Dateien/2725073 Bytes bytegleich mit
identischen Sender-/Empfangsquittungen und complete:true. Kein neuer Export
oder Pixeldecode in445; Raum-/Spuralignment bleibt offen.

147 Tests in vollständig abgeschlossenen Gruppen bestehen. Der vollständige
52er-Owner-Block bricht nach synthetischen Zeitfehlern mit0xC0000409 ab;
von52 getrennten Einzelfällen bestehen zunächst51, einer meldet State.
Die drei betroffenen Fälle bestehen später jeweils einmal einzeln mit dem
alten444- und aktuellen445-Binary. Alle52 Owner-Fälle wurden damit
mindestens einmal erfolgreich einzeln ausgeführt. Der Gruppenfehler bleibt
erhalten und ungeklärt; keine grüne Gesamtsuite oder Timing-Behebung
behauptet. Fristen und Assertions unverändert. Ein24-statt7-Zählfehler
des Prüfhelfers wurde anhand des erfolgreichen Original-Logs korrigiert.

Neuer einmaliger Android-Debug-Abschlusslog je Stream:191 erfolgreiche
Konvertierungen, Maximum112064µs. Er deckt auch äußere Rückkehrpfade durch
Drop ab;445 beobachtet den normalen Stopp, keinen neuen Full-Endpfad.
Tatsächliche Ressourcenprüfung und Grenzen stehen in
`docs/android-screen-originals.md`. Der Kaltstart zeigt erneut einen
SystemUI-ANR, nach Wait bedienbar; keine allgemeine ANR-Behebung.

Acht Android-Raumzugänge,146 Originaldateien und zehn bisherige Exporte
remote bytegeprüft; die47 alten Originaldateien und frühere lokale Bestände
bleiben unverändert. Client/Quelle unter Windows tatsächlicher Exit0,
Android nach Medienabschluss gezielt gestoppt. Eigener AVD und Koordinator
beendet, IME exakt wiederhergestellt, Eingabehelfer deinstalliert, eigene
Weiterleitung entfernt. Keine fremden Dienste oder gemeinsame ADB beendet.
Keine Anhänge, Lieferung, Veröffentlichung oder Installation auf AMBOSS/PRIDE.

Fortsetzung: vollständige neue Sitzung normal exportieren und unabhängig
prüfen; synthetische Owner-Zeitfälle deterministisch absichern; aktuelle
Mac-Quellen neu bauen. Weitere native Medien-, unterbrochene Transfer- und
längere Web-/Native-Mischsitzungen bleiben offen. iOS gemäß858 zurückgestellt,
Lieferung831 erst nach vollständiger nativer Abnahme. Gesamtauftrag Todo.
Belege: `work/task155-turn445-runtime-audit.json`, `work/task155-turn445-checkpoint.json`.
Die folgenden Abschnitte dokumentieren frühere Stände.



## Android-Profilkorrektur und begrenzte Kostenmessung, TASK-0155 /444

Der neue normale ARM64-A5-Client meldet ein exakt nicht unterstütztes
H.264-Baseline-Profil von Java über JNI und den Medienworker bis zur normalen
Raumanzeige. Java liefert nur bei bestätigter Profil-Nichtverfügbarkeit null;
operative Ausnahmen bleiben Fehler. Ein ausgewählter, dann ungeeigneter Codec
wird vor null freigegeben. Es gibt keinen Qualitätsfallback. Ein im normalen
A4-Lauf beobachtetes Rennen wurde zusätzlich behoben: `prepared()` wartet nun
auch durch den Zwischenzustand Finalizing, bis das ursprüngliche Endergebnis
vorliegt. Dadurch verdrängt ein vorläufiger allgemeiner Zustandsfehler die
konkrete Profilursache nicht mehr. Audio und Abschluss-/Joingrenzen bleiben
unverändert. Zwei deterministische Watch-Kanal-Regressionstests decken das ab.

A5-APK: `work/android-build-1402ff340c1b4ca9b9733e1f9961dd5f/localtake-native-arm64-debug.apk`,
37003985 Bytes, SHA-256
`76e3fee3c7c3807c1dd0a6e2777bad9173ef74cd7a40968a9a4dce16bcd74c19`.
Normaler Einstieg, keine Probe-Features, vorhandener Debugschlüssel;
Optimierung3 mit bestehenden Debug-/Overflow-/Unwind-Eigenschaften,
16-KiB-ELF- und ZIP-Prüfungen bestanden. Die Optimierung war bereits Standard
des Buildhelfers und ist keine neue Leistungsänderung. Das frühere A4 bleibt
als Negativbeleg erhalten. Produktions-Javaklassen sind in A4/A5 bytegleich.

155 gezielte Tests der aktuellen Quellen bestehen: Take8, Recorder12,
Encoder78, Android-Owner52 und Stream5. Alle1647 zuvor erfassten Testnamen
bleiben, zwei kommen hinzu. Frühe A2-Owner-Läufe enthielten wechselnde
5-Sekunden-Timeouts bis zum Abbruch mit0xC0000409; eine isolierte Prüfung
scheitert auch im alten439-Testbinary. Diese Fehlerbelege bleiben erhalten;
der spätere vollständige Erfolg beweist keine Behebung ihrer unisolierten
Zeitursache. Keine Frist/Assertion abgeschwächt. Acht permissionfreie SDK-
Profilfälle mit produktiver Java-Klasse bestehen ebenfalls.

Normales A5 auf dem eigenen API36-x86_64-Software-AVD mit ARM64-Übersetzung,
4 GiB/4 Kerne: Die 20-Mbit/s-Vorbereitung zeigt dauerhaft720×1280/30 und
20000000 bit/s samt Hinweis auf eine andere Qualitätswahl, ohne Medien.
Nach expliziter Wahl720p/8 Mbit/s entstehen5,096513s Android-Teilbestand
(3 Segmente/270119 Medienbytes,19 Präsentationen,14 neue Bilder,5 Holds),
erneut `Full` am einen geordneten Übergabeplatz. Windows-B4 sichert beim
regulären gemeinsamen Stopp17,879055s/9 Segmente/234089 Bytes vollständig.
Kein neuer Transfer-/Exportnachweis in444. Begrenzte Messwerte und feldweise
166-Byte-Prüfung stehen in `android-screen-originals.md`.

Die 2-GiB-Ausführung zeigte vor dem Medienversuch einen LocalTake-ANR;
SystemUI-ANRs traten auch bei4 GiB auf. R2 meldete zunächst Start-Timeout,
R3 dagegen Status ok/COLD/8,4s und anschließend den SystemUI-ANR.
Weder allgemeine ANR-Behebung noch physisches Gerät, Hardwarecodec,
Bildrate, Wärme oder kontrollierte Verbesserung gegenüber442 sind belegt.

Alle sieben Android-Raumzugänge,47 Originaldateien und10 Exportdateien
bytegeprüft; alte104 lokale Originale und48 Exporte ebenfalls unverändert.
Eigene Windows-App und synthetische Quelle enden mit tatsächlichem Exit0;
Android erst nach Ende von Projektion/Dienst und Recording-Threads gezielt
beendet, ohne Exit0-Behauptung. Eigener AVD und Koordinator beendet, eigene
Weiterleitung entfernt, IME unverändert; gemeinsame ADB/fremde Dienste
unberührt. Keine Anhänge, Lieferung, Veröffentlichung oder Installation auf
AMBOSS/PRIDE. iOS bleibt gemäß858 zurückgestellt.

Fortsetzung: `work/task155-turn444-checkpoint.json`, Prüfung:
`work/task155-turn444-verification.json`, Lauf:
`work/task155-turn444-runtime-audit.json`. Als Nächstes den gemessenen
Verbraucherpfad einschließlich Konvertierung/Encoder begrenzt weiter
untersuchen und nötige Optimierungen mit unveränderten Qualitäts-, Zeit-,
Farb-, Queue- und Joingrenzen prüfen; danach neuer normaler Android-Take.
Vor weiterer Abnahme aktuelle Windows-/Mac-Quellen neu bauen. Weitere Medien,
unterbrochene Transfers und längere Web-/Native-Mischsitzungen bleiben offen.
Gesamtauftrag Todo und nicht reviewbereit. Die folgenden Abschnitte sind
historische Nachweise ihres jeweiligen Quellenstands.



## Normaler Mac-Raum und Wiederöffnung, TASK-0155 /443

Nutzer879 nennt den bereits freigegebenen ivy-host-executor. Über dessen
PRIDE-AgentManager-Methode command/exec funktioniert die tatsächliche Bedienhilfe:
AX vertraut dem Prozess, System Events bestätigt UI-Zugriff. Der frühere
SSH-Befund beschreibt diesen Executorweg nicht. Die Prüfung im vollen nativen
Ausführungskontext gelingt; weshalb der vorherige eingeschränkte Versuch
AX=false meldete, ist nicht isoliert. Ein normaler AX-Hinweis wurde einmal
angefordert; seine Sichtbarkeit ist nicht belegt. Keine TCC-Einstellung geändert.
Bildschirmaufnahmen bleiben nicht freigegeben und wurden nicht benötigt.

Der unveränderte normale B1-Mac-Kandidat aus434 läuft mit eigenem frischem
Profil als Gast des normalen Windows-B4-Hosts. Der eigene Koordinator bleibt
auf Loopback; ein eigener SSH-Rückwärtstunnel verbindet den Mac. Beitritt,
Direktverbindung und je eine Chatnachricht in beide Richtungen sind über die
normalen Oberflächen bestätigt. Kamera, Mikrofon und Bildschirm bleiben aus.

Nach regulärem Mac-Schließen mit tatsächlichem Exit0 startet derselbe Kandidat
mit demselben Profil neu. „Gespeicherte Räume → Öffnen“ behält Raum- und
Teilnehmer-ID sowie die712-Byte-Zugangsdatei bytegenau. Neue Chatnachrichten
funktionieren wieder in beide Richtungen, ohne zusätzlichen Teilnehmer.
Der alte Chatverlauf wird im neu gestarteten Mac nicht wiederhergestellt;
der laufende Windows-Client zeigt alle vier Nachrichten genau einmal.

Auch der zweite Mac-Lauf und Windows schließen mit tatsächlichem Exit0.
Eigene App-/Monitorprozesse, Tunnel und Koordinator sind beendet. Profile,
Originale und frühere Negativbelege bleiben erhalten; nur eigene temporäre
Koordinatorkopie und überflüssige Einladungseingabe wurden entfernt.
Zwei Dokumente geändert, keine Produkt-/Testquellen, Builds oder Rust-/Java-Suiten.

Dies bestätigt den vorhandenen B1-Raum-/Chatpfad, keine aktuelle Mac-Medienabnahme.
Seine806 eingefrorenen Eingaben bleiben auf PRIDE bytegleich;26 davon weichen
inzwischen im Checkout ab, darunter gemeinsame Core-/Slint-Dateien. Vor weiterer
Mac-Abnahme ist der aktuelle Stand neu zu bauen. Android-Druckdiagnose und
verständliche Profilablehnung aus442 bleiben der nächste Umsetzungsschritt.
Gesamtauftrag Todo; iOS gemäß858 zurückgestellt, Lieferung aus831 erst nach
vollständiger nativer Abnahme. [Paritätsmatrix](native-parity.md) und
work/task155-turn443-checkpoint.json führen Nachweise und Fortsetzung.

## Normale Android-Originale und Teilbestand, TASK-0155 /442

Der unveränderte A3-Android-Client aus439 wurde mit dem normalen B4-Windows-Host
aus440 tatsächlich über die Oberfläche geprüft. Der eigene API36-AVD mit
ARM64-Übersetzung besitzt nur Software-AVC bis12Mbit/s: Das normal gewählte
20Mbit/s-Profil scheitert in Hoch- und Querformat ohne Medien. Eine isolierte
SDK-Diagnose mit exakt produktiver `VideoEncoder.java` bestätigt diese Grenze;
8Mbit/s öffnet. Die normale Fehlermeldung soll die Profilablehnung noch klar erklären.

Bei ausdrücklich gewähltem720p/8Mbit/s entstehen echte Android-Originalbilder,
aber Überlast im geordneten einzelnen Bildübergabeplatz beendet den Besitzer.
Regulärer Host-Stopp rettet2,473780s in zwei Segmenten als Teilbestand. Windows
sichert37,418162s in18 Segmenten. Der echte Datenkanal überträgt9 Android-Dateien
mit153663 Bytes bytegleich und übereinstimmenden Quittungen `complete:false`.

Normaler Android-Aufnahmeexport und Windows-Sitzungsexport stimmen für Android
bytegleich überein. Das Roster und30 Metadatendateien sind geprüft; alle155
Bildpakete entsprechen den Originalen und dekodieren unabhängig in1280×720.
Android bleibt ausdrücklich unvollständig, gemeinsame Timeline und Löschfreigabe
bleiben unbestätigt. Kein vollständiger Android-Take, physischer Gerätetest oder
Bildraten-/Dauerlastnachweis behauptet. Die zwei vorigen Fehlerbestände bleiben erhalten.

Nur drei Dokumente ändern sich; Produktquellen und Buildhelfer bleiben erhalten.
Keine neuen Produktbuilds oder Rust-/Java-Suiten; kleine SDK-/Fensterhilfen wurden
getrennt gebaut, verwendet und bereinigt. Eigene Prozesse und AVD beendet,
Tastatur/Rotation/ADB-Weiterleitung zurückgesetzt, sechs Raumidentitäten und
Originale erhalten. [Android-Details](android-screen-originals.md),
[Paritätsmatrix](native-parity.md) und `work/task155-turn442-checkpoint.json`.
Nächster Schritt sind Druckdiagnose und Profilfehlerweitergabe; Gesamtauftrag Todo.

Die während der Übergabe eingegangene Antwort876 „wieder da“ auf die
Mac-Bedienfrage861 wurde aufgenommen. PRIDE/AgentManager sind aktuell erreichbar;
die neue passive SSH-Prüfung zeigt weiterhin keine Bildschirm- oder
Bedienfreigabe für diesen Prozess. Keine TCC-Änderung und kein Mac-Appstart.
Frage877 konkretisiert deshalb Nutzerbedienung oder vorhandenen freigegebenen
Fernbedienweg; die unabhängige Arbeit bleibt Todo. Aktualisierte Fortsetzung:
`work/task155-turn442-checkpoint-a2.json`.

## Normale Windows-Abnahme, TASK-0155 /441

Der unveränderte B4-Produktclient aus440 wurde mit getrennten Host-/Gastprofilen
über die normale Oberfläche geprüft: eigene1920×1032-Fenster, ausdrückliche
Systemauswahl, separate Originalfreigabe, Kamera/Mikrofon und Screen-Live aus.
Regulärer gemeinsamer Stopp beendet je13 Screen-Segmente mit rund27,012s.
31 Gastdateien/1561519 Bytes kommen über den echten Datenkanal bytegleich beim
Host an; Sender- und Empfangsquittung stimmen überein.

Der normale Sitzungsexport enthält beide vollständigen Teilnehmerbestände,
zwei MP4s und36 bytegleiche Metadatendateien. Alle133 kodierten Bilder und
Zeitwerte entsprechen unabhängig geprüft den Originalsegmenten; Edge dekodiert
alle133 in voller Größe. Beide Prozesse schließen mit Exit0, starten mit den
gleichen Profilen neu und öffnen den gespeicherten Raum. Quellen bleiben aus.
Erneute Übertragungsprüfung erhält alle122 Archivdateien samt Quittungen und
Änderungszeiten. Beide neu gestarteten Prozesse schließen ebenfalls mit Exit0.

Dies ist ein kurzer Screenlauf auf einem Windows-Rechner über Loopback, keine
Abnahme unterbrochener Übertragung, weiterer Sensoren, langer Mischsitzungen
oder Dauerlast. Der Export weist weiterhin unbestätigte gemeinsame Timeline
und fehlende Löschfreigabe aus. Die15-Sekunden-Uhrprojektion lässt17 von26
Segmenten ausdrücklich unzugeordnet. Details und Grenzen stehen in der
[aktuellen Paritätsmatrix](native-parity.md) und den
[Windows-Belegen](windows-screen-capture.md). Keine neue Kompilation oder
Rust-/Java-Teständerung. Fortsetzung: `work/task155-turn441-checkpoint.json`.

## Windows-Buildweg seit TASK-0155 /440

Mit PowerShell 7 und vorhandener MSVC-/CMake-/Ninja-Umgebung:

```powershell
pwsh -NoProfile -File scripts/native-build.ps1
```

Die Buildaktion erstellt normale Workspace-Binaries offline/locked mit
Standardfunktionen, höchstens zwei Jobs und Stufe 3 nur für die Anwendung
`localtake-native`. Abhängigkeitsprofile, Assertions und Überlaufprüfungen
behalten ihre Einstellungen. Die Testaktion ist unverändert; optionale
Probe-Beispiele werden ausdrücklich über ihre jeweiligen Prüfwege gewählt.
Der alte breite Beispielbuild scheitert derzeit an veralteten Imports und ist
kein erfolgreicher Nachweis. Der korrigierte Produktbuild B4 besteht; seine
normalen Features und tatsächlichen Profile sind geprüft.

Der normale B2-Einzelbuild mit derselben Anwendungsoptimierung hat auf ENVY
eine 15,520555 s lange Aufnahme des eigenen maximierten Fensters regulär gesichert,
exportiert und lokal in ein zweites Archiv übernommen; alle 36 exportierten
Bildpakete und Dekodierungen sind geprüft. B4 besitzt eine andere Binärdatei aus
Workspace-Featurevereinigung; sein eigener Lauf ist oben unter441 beschrieben.
Weitere normale Medien-, unterbrochene Transfer- und Mischsitzungsabnahme bleibt offen.
[Aktuelle Parität](native-parity.md) und [Windows-Einzelbelege](windows-screen-capture.md)
führen Grenzen und frühere Fehler getrennt. Gesamtauftrag bleibt Todo; iOS
gemäß 858 zurückgestellt. Historischer Buildbeleg: `work/task155-turn440-checkpoint.json`.

## Historischer Stand 378

Stand 13.11.2026, TASK-0155 /378. Die normale iOS-Kameraauswahl bietet jetzt „Ausrichtung bei Kamerawahl automatisch übernehmen“. Nur die ausdrückliche Wahl einer aufgelisteten Kamera liest deren RotationCoordinator-Winkel. 0°, 90°, 180° und 270° werden exakt übernommen; unbekannte oder nicht passende Winkel führen zu einer verständlichen Ablehnung ohne Ersatzwahl. Die Auswahl bleibt für den Raum fest. Für eine neue Lage den Raum trennen und die Kamera erneut bestätigen; keine laufende Aufnahme ändert still ihre Geometrie. Manuelle 0°-/90°-Wahl bleibt verfügbar.

Livebild und Originale verwenden dieselbe feste Ausrichtung, exakte Ausgangsmaße und ungespiegelte Pixel. Originalmetadaten unterscheiden alle vier Winkel ausdrücklich; gleiche Bildmaße allein reichen für 0°/180° oder 90°/270° nicht. Ein Originalworker mit dem anderen Winkel wird vor SDK-Erzeugung abgewiesen. 720p/1080p/2160p, Uhrfakten, Bitraten und Speichergrenzen bleiben erhalten. Der vorhandene AVFoundation-DataOutput dreht die Pixel; kein zusätzlicher Rust-Rotationspuffer, Worker, Timer oder KVO-Beobachter. Der kurzlebige Coordinator wird vor Rückkehr aus der Kamerawahl freigegeben. Checkbox, Status und Liste allein erzeugen ihn nicht.

148 verschiedene gezielte portable Rust-Fälle bestanden, darunter acht neue; zehn bestehende optierende Fälle bleiben ignoriert. Alle 1307 bisherigen Testnamen sind erhalten, Inventar 1315. Der normale unsignierte iPhoneOS-ARM64-Xcode-App-Build, Cargo, der tatsächlich abgewartete Worker und die unabhängige Paketprüfung enden mit Exit 0. Mindestziel iOS 17.0, SDK 27.2, cfg(test) aus, Defaultfeatures, offline/locked, zwei Jobs und strikter FFI-Pass. Die neue Objective-C-SDK-Fixture besteht gegen arm64/iOS 17 mit -Werror. 595 bytegenaue native Eingaben, 6.427.775 Bytes; das vollständige Paket enthält drei Dateien mit insgesamt 146.182.467 Bytes. 75 Cargo-Warnungen bleiben, davon drei neue SDK-Methodennamen, sowie der bestehende generische Xcode-Zielplatzhalterhinweis. Die drei früher behobenen Paketwarnungen bleiben aus.

Der Gesamtauftrag bleibt Todo. Offen bleiben Android-Screen-Zeit-/Farbverträge, vollständige native Medien-/Mischsitzungsparität und praktische Kamera-/Lage-/UHD-/Dauerlast-/Geräte- sowie Release-/Archivabnahme. Die automatische Auswahl ist keine kontinuierliche Drehung innerhalb eines Raums. Der Nutzer prüft native Apps bei Bereitschaft; gestrichene Web-Handy-/Wärmetests bleiben gestrichen. Mac-Normalbuild und eigenständige Screenvorschau behalten 377-Herkunft, Windows/Android 376, Simulator 371. Die portablen SDK-/AVC-Ränder sind synthetisch; keine App, Kamera, Bewegungsabfrage oder sichtbares Fenster wurde bei dieser Prüfung gestartet.

[Paritätsmatrix](native-parity.md), [Anforderungsabgleich](acceptance.md) und [iOS-Kameraausrichtung](ios-camera-orientation.md) trennen Umsetzung, Builds und praktische Abnahme. Maßgeblich: work/task155-turn378-checkpoint.json, Prüfbericht und Originalindex. 52 exakte Text-/Metadatennachweise lokal gesichert; Programme bleiben auf PRIDE. .env und Cargo.lock bytegleich, .env nicht übertragen. Keine Installation, Signierung, Veröffentlichung oder Anhänge. Alle eigenen Buildprozesse und die an den jeweiligen Supervisor gebundenen temporären Wachhalter sind beendet.

## Historischer Stand 377: eigenständige Mac-Vorschau

Stand 13.11.2026, TASK-0155 /377. Der normale Mac-Client bietet nun lokale Bildschirm-/Fenstervorschau auch ohne Liveversand oder Originalaufnahme. Ausdrückliche Auswahl im geöffneten Raum, 320×180 bei höchstens 5 Bildern/s; kein Encoder oder Publisher. Pause beendet diese reine Vorschauquelle. Quellenwechsel und Raum-/Lifecycleabschluss behalten die tatsächlichen Besitz-/Joinregeln.

391 verschiedene gezielte portable Rust-Fälle bestanden, darunter zwölf neue; drei bestehende optierende Fälle bleiben ignoriert. Alle 1295 bisherigen Testnamen sind erhalten, Inventar 1307. Der normale unsignierte Mac-ARM64-Build, die SDK-Fixture und der tatsächlich abgewartete Worker bestehen mit Exit 0. Mindestziel macOS 12.0, SDK 27.2, Fixtureziel 14.0, strikter FFI-Pass und 26 verbleibende Cargo-Warnungen. Windows-/Android-/iPhoneOS-Normalbuilds behalten 376-Herkunft, der Simulator 371-Herkunft. Das sind keine ausgeführten Apple-Callbacks, reale Bildschirmaufnahme oder Last-/Geräteabnahme.

Gesamtauftrag weiter Todo: automatische iOS-Orientierung, Android-Screen-Zeit-/Farbverträge, native Medien-/Mischsitzungsparität sowie praktische Geräte-/UHD-/Releaseabnahme sind offen. [Aktuelle Parität](native-parity.md) und [Anforderungsabgleich](acceptance.md) trennen Umsetzung, Builds, portable Prüfungen und offene Laufzeitabnahme. Quellen, Ergebnisse und Fortsetzung: work/task155-turn377-checkpoint.json. Keine neuen Anhänge, Sensorstarts oder Veröffentlichung.

## Historischer Stand 376: iOS-UHD-Hochformat


Stand 13.11.2026, TASK-0155 /376. Der aktuelle native Produktstand erweitert feste iOS-Kameraoriginale um 2160×3840 / 30 fps / 50 Mbit/s. Mac-Screenoriginale bis SDR3840×2160 bestehen seit 375. 220 verschiedene gezielte portable Rust-Fälle des aktuellen Stands bestehen, darunter sechs neue. Alle vier normalen Debug-Zielbuilds sind tatsächlich erfolgreich: Windows x64, macOS ARM64, Android ARM64 und vollständiges unsigniertes iPhoneOS-ARM64-App-Paket. Der Simulator behält 371-Herkunft.

Der Gesamtauftrag bleibt unvollständig. Automatische iOS-Orientierung, eigenständige Mac-Screenvorschau, Android-Screen-Zeit-/Farbverträge, native Medien-/Mischsitzungsparität sowie praktische Geräte-/UHD-/Releaseabnahme sind offen. [Aktuelle Parität](native-parity.md) und [Anforderungsabgleich](acceptance.md) trennen implementierte Funktionen, tatsächliche Builds, portable Prüfungen und offene Laufzeitabnahme. Fortsetzung und genaue Quell-/Buildpins: work/task155-turn376-checkpoint.json.

Die nachfolgenden Stände bleiben historisch. Insbesondere gesperrte Quellen, fehlende Apple-Builds oder frühere offene Webfragen gelten nicht unverändert für den heutigen Stand. Web-Wiederaufnahme und Lastverbesserungen sind seit 354 produktiv; die in 759 gestrichenen Web-Handy-/Wärmetests bleiben gestrichen. Keine neuen App-/Sensorstarts, Artefaktanhänge oder Veröffentlichung.

## Historischer Stand 334: damalige Zusammenfassung


Stand 12.11.2026, TASK-0155 / 334; nativer Produktquellstand weiterhin 326.
Dieser Abgleich ändert keine Produktquelle und führt keinen neuen Build oder
Medienlauf aus. Die [Paritätsmatrix](native-parity.md) trennt normale Funktionen,
private Adapter, tatsächliche Builds, synthetische Prüfungen und Geräteabnahme.
Der Gesamtauftrag bleibt unvollständig; die frühe Web-Ausfallvermeidung hat
gemäß Nutzerkommentar 721 Vorrang. Den erreichten Web-Stand bis 333 und die
nächste offene Ordnerprüfung beschreibt der [Anforderungsabgleich](acceptance.md).

- Windows besitzt Screen-Live/-Originale und rostergebundenen Sitzungsexport.
  Frühere Normalclient-/synthetische Mischsitzungsbelege und der Windows-Unitbuild
  326-a3 mit 152 gezielten portablen Fällen haben getrennte Herkunft; physische
  Sensor-/Ausgabe-/Schlaf-/Datenträgerabnahme bleibt offen.
- macOS hat historische tatsächliche Normalclient-/device_probe-Builds sowie
  den in Review 314 bestätigten Unitbuild 313 mit vier synthetischen Fällen.
  Die spätere ausdrückliche Mikrofonanbindung 326 ist auf Windows portabel
  geprüft; ihr Mac-Zielbuild fehlt. Normale Kamera-/Screenwahl bleibt gesperrt.
- Android hat tatsächliche ARM64-/frühere APK-/AVD-Nachweise, weiterhin gesperrte
  normale Kameraauswahl und nur Screen-Vorschau. Physische Geräte-/Medienparität
  und Screen-Live/-Originale bleiben offen.
- iOS hat den tatsächlich kompilierten und unsigniert gelinkten normalen
  iPhoneOS-arm64-Debugbuild des eingefrorenen Audio-/Kameraquellstands 322:
  Exit 0, Minimum 17.0/SDK 27.2, 72 Warnungen; Review 325 bestätigt. Die 84
  portablen Windows-Fälle aus 322-a2 sind kein Apple-Laufzeittest. Portrait,
  reale Routen/Sensoren/Dateidialoge und vollständige Mischsitzungen sind offen.

TASK-0174/0175 sind für ihre begrenzten geprüften Umfänge abgenommen und
archiviert. Dies startet keinen weiteren Applelauf. Die alten Fragen 261/264/481
sind keine aktuellen Warteauslöser; bei Sichtung 334 hat der Root keine offene
Frage oder Abhängigkeit. Dieser Task hat keinen neuen Softwarestand ausgerollt.

Die folgenden Abschnitte bewahren den zeitgebundenen Verlauf. Aussagen wie
„Screen inaktiv“, „Sitzungsexport offen“, „Apple-Build fehlt“ oder „Frage offen“
im alten Stand beschreiben dessen damalige Grenzen. Für den heutigen Umfang
gelten die verlinkte Matrix und ihre fallgebundenen Einzelbelege. Lokale
Quell-/Buildreferenzen: `work/task155-turn314-review.json`,
`work/task155-turn325-review.json` und `work/task155-turn326-result.json`.

## Historische Einleitung vom 05.11.2026

Stand 05.11.2026; Vorprüfung vom 02.11.2026. Der erste Windows-Client für Räume,
Chat, gemessenem Raumzeitbezug und Wiederverbindung ist implementiert, als Debug-EXE gebaut und mit dem
Webclient geprüft. Der RTC-Transport ist im Raumautomaten und Windows-Client
mit getrennten Sende- und Empfangsfähigkeiten integriert. Eine ausdrückliche Freigabe
vor dem Raumöffnen aktiviert die erste Kamera und das erste Mikrofon auch vor und
nach der Aufnahme mit getrennten Liveprofilen. Eine eigene, anfangs ausgeschaltete lokale
Vorschaufreigabe erlaubt Kameraansicht auch ohne Liveversand. Audio sendet Opus in Mono mit
48 kHz und 48 kbit/s Zielbitrate. Windows-Opus-Audioempfang und eine ausdrücklich
einschaltbare Standardausgabe für Kommunikation sind implementiert. Windows
empfängt außerdem H.264-Kameras mit begrenzter, pausierbarer Slint-Anzeige;
der Bildschirmslot bleibt inaktiv.
Der optionale Kern schreibt und prüft lokale WAV-/MP4-Segmente,
Aufnahmeabschlüsse und Originaltransfer einschließlich Recovery und Belegen.
Hostempfang und Gastversand sind mit Raumautomat, RTC und expliziter Ablagewahl verbunden;
Windows bietet eine manuelle Geräteübersicht mit gespeicherten Audioformaten,
ohne Kamera oder Audiostream zu starten;
ein Windows-H.264-Encoderadapter erzeugt aus synthetischen NV12-Bildern im
Probetreiber unabhängig dekodierte Originalsegmente;
ein explizit freigegebener Windows-NV12-Kamerapfad ist im Raumactor und der
Slint-Aufnahmesteuerung implementiert/kompiliert, aber nicht mit einem Sensor geprüft.
Mehrere Windows-Kamera-/Mikrofonquellen und reine Audioräume sind in Slint/Raumadapter
angebunden. Normale Live-Kamera-/Opus-Audiofreigabe und getrennte Pause sind implementiert; Bildschirm-Livepfade,
Sitzungsexport mit gemeinsamer Timeline und weitere Plattformadapter bleiben offen.
Audioexport aus bestätigten WAV-Segmenten ist im Kern/CLI und in Slint mit
besessenem Dateiauftrag implementiert. Begrenzter AVC-MP4-Remux ist im Kern/CLI
und über denselben Dateibesitzer in Slint angebunden. Ein gemeinsamer
Export eines Teilnehmerbestands mit bekannten Originalmetadaten ist im Kern/CLI
und über denselben Auftrag in Slint implementiert. Ein rostergebundener Mehrteilnehmer-
Snapshotexport ist zusätzlich im Kern/CLI und über denselben Dateibesitzer in Slint angebunden.
Der native Host sichert die erwarteten Teilnehmer inzwischen separat als
Sitzungsroster, auch ohne bereits vorhandene Medien. Dieses Roster ist noch
nicht Bestandteil des Teilnehmerexports.
Vorhandene Web-Archiv-/Transferbelege erscheinen getrennt in der nativen
Metadatenübersicht. Eine ausdrückliche Kern-/CLI-/Slint-Aktion prüft den Web-
Inventarfingerprint im unten beschriebenen Profil und gelistete Ausgabedateien
gegen ihre Größen und Hashes. Medienabdeckung, verifizierte Übernahme und
Originalfreigabe bleiben davon getrennt und offen.
Dieses Dokument ist der Arbeitsstand für die
beauftragte Umsetzung, keine vollständige Plattformabnahme. Bekannte Web-Softwarefehler wurden
mit den in [verification.md](verification.md) genannten Prüfungen bearbeitet;
physische Ordner-/Pixel-/Viergeräte- und Lastnachweise bleiben offen. Die neuen
Vierprofil-Lastversuche auf ENVY waren nicht erfolgreich.

## Windows-Systemunterbrechung

Die normale Anwendung registriert vor dem Raumactor die nativen Suspend-/Resume-
Callbacks über `PowerRegisterSuspendResumeNotification`. Die Registrierung bleibt
bis nach dessen tatsächlichem Ende besessen und wird danach abgemeldet. Der
Callback verändert nur ein begrenztes Watch-Signal; keine Dateioperation,
Geräteöffnung, Bedienqueue oder wartender Join im Callback. Nie wiederverwendete
Kontextkennungen werden vor der Abmeldung gesperrt; verspätete Callbacks
dereferenzieren keinen bereits freigegebenen Besitzer.
[Microsoft: Registrierung](https://learn.microsoft.com/en-us/windows/win32/api/powerbase/nf-powerbase-powerregistersuspendresumenotification),
[Callback](https://learn.microsoft.com/en-us/windows/win32/api/powrprof/nc-powrprof-device_notify_callback_routine),
[Abmeldung](https://learn.microsoft.com/en-us/windows/win32/api/powerbase/nf-powerbase-powerunregistersuspendresumenotification).

Der gemeinsame Raumkern behandelt die Unterbrechung vor einer vollen Bedienqueue.
Auch eine rasche Suspend-/Resume-Folge behält ihre neue Kennung. Er signalisiert
Raum/Medien und gegebenenfalls Dateiauftrag zuerst gemeinsam den Abbruch und wartet
dann auf beide tatsächlichen Abschlüsse. Auch nach abgebrochenem Close-Await bleiben
ihre Joins sowie Profil-/Archiv-/Identitätsbesitzer erhalten. Gespeicherte Raumzugänge
und Originale werden nicht gelöscht. Ein laufender Take endet als Teilbestand, ein
fertiger Bestand bleibt fertig. Resume öffnet weder Raum noch Quelle und startet
keinen Take. Die Oberfläche zeigt den Grund und verlangt bewusstes Wiederöffnen.
Nur ein Öffnungsauftrag mit der aktuell dargestellten Unterbrechungskennung kann
diese Sperre aufheben; alte, unbestätigte oder während eines wartenden Joins
überholte Aufträge werden abgewiesen. Während Suspend werden auch neue
Dateiaufträge abgewiesen.

Beim Wiederöffnen derselben gerade geschlossenen Identität im laufenden Prozess
wird außerdem der tatsächlich abgewartete finale Recorderstatus erneut angeboten.
Gespeicherter Server-/Raumschlüssel, Teilnehmer-ID und finale Aufnahme-ID müssen
passen; nur der entsprechende aktuelle Koordinator-Take erhält diese Meldung.
Das beseitigt einen zuvor reproduzierten blockierten Folgetake, dessen alter
Teilbestand erst nach Transportende fertig wurde. Die Meldung startet keine
Quelle/Vorbereitung, verändert keine Originale oder Bereitschaft und bestätigt
keinen Transfer. Verspätete Prepare-Nachrichten des abgeschlossenen Takes werden
abgewiesen. Diese flüchtige Übergabe wird inzwischen durch die unten beschriebene
dauerhafte Meldung des letzten geordnet geschlossenen Takes ergänzt.

Das ist ein geordneter Abbau nach empfangener Meldung, keine Zusage für
ununterbrochene Hintergrundaufnahme oder rechtzeitigen Flush. Windows nennt
ungefähr zwei Sekunden Bearbeitungszeit und kann die Anwendung danach unterbrechen.
Blockierende OS-/I/O-Aufrufe haben weiterhin keine harte Abschlussfrist. Bereits
gesicherte Präfixe bleiben unabhängig von der Meldung wiederherstellbar; ungesicherte
Enden können fehlen. Echter Systemschlaf, Modern Standby, Datenträger-/Rechteentzug
und reale Geräte bleiben gesonderte Abnahmen. Auf anderen Plattformen ist dieser
OS-Adapter noch nicht vorhanden.
[Microsoft: Suspend-Grenze](https://learn.microsoft.com/en-us/windows/win32/power/pbt-apmsuspend).

## Letzter Aufnahmeabschluss nach Programmneustart

Nach einem geordneten Raumabbau wird der letzte tatsächlich beendete Recorder-
status im privaten Profil gespeichert. Erst Recorder, Roster-Dateiarbeiter und
Wiedergabe abwarten, dann die Datei schreiben und zurücklesen; Profil-, Raum-
identitäts- und Ablagebesitzer bleiben bis zum tatsächlichen Dateithreadende
gehalten. Derselbe vorhandene Dateiauftragsbesitzer schützt auch abgebrochenes
Warten. Kein zusätzlicher Timer oder Hintergrundscan.

`recording-completions/<Raumschlüssel>.json` enthält Version 1, den aus normalisiertem
Server und Raum gebildeten Schlüssel, Teilnehmer-ID und finale Statusdaten.
Ein Datensatz je gespeicherter Raumidentität, höchstens 64 KiB und 16 eindeutige
Quellen; keine Zugangstokens, Gerätekennungen oder Medien. Ein neuer Take ersetzt
den Vorgänger atomar über eine im selben Ordner geschriebene, geflushte temporäre
Datei. Identische Wiederholung desselben Takes schreibt nichts. Widersprüchliche
oder beschädigte Vorgänger bleiben erhalten und werden nicht überschrieben.

Die Raumöffnung liest den Datensatz vor Erzeugung der Medienadapter. Nur die
exakte gespeicherte Server-/Raum-/Teilnehmerbindung wird akzeptiert; unlesbare,
überlange oder nicht finale Daten sperren diese Öffnung. Ein fehlender Datensatz
erzeugt keine Meldung. Erst im authentifizierten Raum und nur für die aktuelle
passende Koordinator-Take-ID wird der historische Abschluss erneut angeboten.
Kein Captureplan, Bereitschaftsbit oder Gerätewahl wird wiederbelebt. Späte
Vorbereitung desselben Takes bleibt abgewiesen. Öffnen und Schließen ohne neuen
Take ändert die Datei nicht.

Nach der Wartungsfreigabe am 05.11.2026 wurden alle 448 Eingaben und 17 Belege des
Checkpoints unverändert bestätigt; die 461 grünen Workspace-Rusttests vom Vortag
werden für exakt denselben Quellstand übernommen. Der normale Windows-Client
und die drei benötigten Beispiele wurden frisch gebaut. Vier neue synthetische
Raumfälle prüfen gemischte und reine Audioaufnahmen jeweils als Teilbestand und
fertigen Bestand: drei neue Prozesse je Profil, exakte Identität und Statusmeldung,
keinen automatischen Quellen-/Takebeginn, ausdrücklich neuen Folgetake und
unveränderte Datei beim anschließenden Öffnen/Schließen ohne Aufnahme.
Ein zusätzlicher Prozess mit falsch gebundener Historie wird vor Medienadaptern
abgewiesen; die fehlerhaften Bytes und vorhandenen Originale bleiben erhalten.
Insgesamt 13 Prozessstarts, acht Teilnehmeraufnahmen. Die zehn Aufnahme-Raumfälle,
fünf Suspend-Raumfälle, Slint-Callbacks und drei Kern-Featurechecks bestanden
ebenfalls frisch. Das sind synthetische Windows-Nachweise, keine physischen
Quellen, echter Systemschlaf oder Abnahme weiterer Betriebssysteme.

Dies ist eine historische Statusübergabe, keine frische Prüfung der Originale,
Transferquittung oder Freigabe zur Originalentfernung. Ein harter Abbruch vor
dieser Speicherung kann weiterhin eine Abschlussmeldung hinterlassen, die nur
im alten Prozess vorhanden war. Ein vorher gespeicherter anderer Take wird
dann nicht für den aktuellen Take umgedeutet. Original-Recovery und fehlende
ungesicherte Aufnahmeenden bleiben gesondert zu behandeln. OS-/I/O-Aufrufe haben
weiterhin keine harte Abschlussfrist oder allgemeine Stromausfallgarantie.

## Unterstützung und Lizenz

Die veröffentlichte Rust-Version von Slint ist 1.18.1 mit Rust-Mindestversion
1.92; ENVY hat Rust 1.99.1. Slint und slint-build sind gemeinsam auf 1.18.1 fixiert,
die Auflösung steht in Cargo.lock. Alle zuvor gesperrten Registry-Versionen
blieben erhalten. Der Server behält seine deklarierte MSRV 1.90 und bleibt das
Standardmitglied für unqualifizierte Cargo-Befehle. Native Pakete werden explizit
mit -p gewählt. Der Server-Dockerbuild kopiert auch die neuen Workspacequellen
für die Manifestauflösung, baut weiterhin nur das Serverbinary. Kein Dockerimage
mit Rust 1.90 wurde in diesem Arbeitsschritt neu gebaut.
[Slint-Paketmetadaten](https://crates.io/api/v1/crates/slint/1.18.1),
[Rust-Plattformunterstützung](https://doc.rust-lang.org/rustc/platform-support.html).

Die Slint Royalty-free Desktop, Mobile, and Web Applications License 2.0 erlaubt
die Integration in gewöhnliche Desktop-/Handy-Apps ohne Lizenzgebühr. Für die
Clients erfolgt deren Attribution über das AboutSlint-Widget im vom Hauptmenü
Hilfe → Über LocalTake erreichbaren Dialog; dieser Weg wurde im echten Windows-
Fenster geprüft. Lizenzhinweise bleiben erhalten.
Keine eigenständige Verteilung der Slint-Bibliothek, kein öffentliches Slint-API
als Toolkit, keine Embedded-Nutzung. Der Projektcode wird dadurch nicht neu
lizenziert; im vorhandenen Repository wurde keine eigene LICENSE-Datei gefunden.
Die Lizenz jeder zusätzlich gewählten Medien-/Transportbibliothek ist separat
zu prüfen.
[Versionsgebundener Lizenztext](https://github.com/slint-ui/slint/blob/v1.18.1/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md).

| Plattform | Offizieller Slint-Weg                                                           | Für einen tatsächlichen Build erforderlich                                                         |
| --------- | ------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------- |
| Windows   | Rust-Desktop; dokumentierte Tests auf Windows 10 x64 sowie Windows 11 x64/ARM64 | MSVC/Windows SDK, lokale ausführbare Anwendung; Verpackung erst nach funktionsfähigem Client       |
| macOS     | Rust-Desktop, App-Bundle/Xcode-Projekt                                          | Mac, passendes Rust-Ziel, Xcode; XcodeGen für den dokumentierten Paketweg                          |
| Android   | Rust-cdylib, android-activity, Android-Einstiegspunkt                           | SDK, NDK, passendes Rust-Ziel und APK-Buildweg; JNI/Activity-Anbindung für native Systemfunktionen |
| iOS       | Rust, Winit und Skia                                                            | macOS/Xcode/XcodeGen, getrennte Geräte-/Simulatorziele und deren SDKs                              |

Quellen: [Windows](https://docs.slint.dev/latest/docs/slint/guide/platforms/desktop/windows/general/),
[macOS-Paketierung](https://docs.slint.dev/latest/docs/slint/guide/platforms/desktop/macos/packaging/),
[Android](https://docs.slint.dev/latest/docs/slint/guide/platforms/mobile/android/),
[iOS](https://docs.slint.dev/latest/docs/slint/guide/platforms/mobile/ios/).

## Medien, GPU und Betriebssystemgrenzen

Slint stellt die Oberfläche bereit. Die folgenden SDKs sind geprüfte Ansatzpunkte;
die Windows-Metadatenabfrage ist implementiert, vollständige Captureadapter und
die Festlegung auf eine Medienbibliothek stehen noch aus:

| Plattform | Kamera/Mikrofon und Originalencoder                                                                                                                                                                                                                       | Dateien, Rechte und Lebensdauer                                                                                         |
| --------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------- |
| Windows   | MMDevice-/MF-Metadaten, NV12/H.264-/WASAPI-Raumpfad, Mehrquellenfreigabe, Kameravorschau, freigegebenes H.264/Opus auch zwischen Takes implementiert; Opus-/H.264-Empfang mit WASAPI/Slint; physische Abnahme und Bildschirm offen | Nativer Ordnerdialog, Dateisperren und dauerhafte Commits; Entzug/Entfernen eines Datenträgers und Suspend behandeln    |
| macOS     | AVFoundation-Capture mit Pixel-/Audiopuffern; VideoToolbox-Kompression                                                                                                                                                                                    | Native Dateiauswahl, gegebenenfalls Sandbox-Freigaben, Kamera-/Mikrofonrechte und Suspend                               |
| Android   | Camera2 beziehungsweise CameraX nach Medienprobe; AudioRecord einschließlich Float-PCM; MediaCodec nach Geräteprüfung                                                                                                                                     | SAF-URI statt angenommener normaler Dateipfade, persistierbare Freigabe, Activity-/Prozesswechsel und Hintergrundregeln |
| iOS       | AVFoundation und VideoToolbox; tatsächliche Quellen-/Formatfähigkeiten abfragen                                                                                                                                                                           | System-Dateiauswahl/Freigabe, AVAudioSession-Unterbrechungen, Scene-Lifecycle und Suspend                               |

Primärquellen: [Windows-Capture](https://learn.microsoft.com/en-us/windows/win32/medfound/audio-video-capture-in-media-foundation),
[H.264-MFT](https://learn.microsoft.com/en-us/windows/win32/medfound/h-264-video-encoder),
[AVFoundation](https://developer.apple.com/documentation/avfoundation/capture-setup),
[VideoToolbox](https://developer.apple.com/documentation/videotoolbox/vtcompressionsession),
[Camera2](https://developer.android.com/media/camera/camera2),
[AudioRecord](https://developer.android.com/reference/android/media/AudioRecord),
[MediaCodec](https://developer.android.com/reference/android/media/MediaCodec),
[Android-Dateifreigaben](https://developer.android.com/training/data-storage/shared/documents-files).
Google empfiehlt CameraX für gewöhnliche Kameraanwendungen; die Wahl von Camera2
für getrennte Original-/Live-Puffer müsste durch den konkreten Bedarf begründet
werden. AudioRecord garantiert nicht auf jedem Gerät 48 kHz oder Stereo; echte
Parameter müssen wie im Webclient sichtbar bleiben. Auch eine bekannte
H.264-Schnittstelle garantiert noch keinen Hardwareencoder für jede Konfiguration.

Bildschirmfreigabe braucht jeweils einen eigenen Adapter und eine bewusste
Systemfreigabe. Wichtig für die Apple-Planung: Das aktuelle Apple-Beispiel für
ScreenCaptureKit auf iOS benötigt **iOS 27+** und dokumentiert Systempicker und
eigene Hintergrundmodi. Für ältere iOS-Ziele ist der ReplayKit-Weg separat zu
prüfen. Deshalb weder Bildschirmfreigabe pauschal streichen noch die neuen APIs
ohne Versionsprüfung verwenden.
[Apple-iOS-Beispiel](https://developer.apple.com/documentation/screencapturekit/capturing-screen-content-on-ios),
[ReplayKit](https://developer.apple.com/documentation/replaykit).
Windows Graphics Capture, Android MediaProjection, Apple-Dateifreigaben und
Hintergrundrechte benötigen vor ihrer Adapterumsetzung noch die konkrete
SDK-/Versionsprüfung.

Slint Image ist an den UI-Thread gebunden. Medienjobs dürfen keine Slint-Objekte
zwischen Threads verschieben. Das aktuelle WGPU-30-Interop ist ausdrücklich
instabil und setzt dasselbe Device/Queue voraus; daraus folgt kein automatischer
kopierfreier Import von MF-/Android-/Apple-Capturetexturen. Renderer und GPU-Interop
erst nach einer kleinen echten Medienprobe festlegen. UI-Updates begrenzen und
keine Vollbildkopie je Statusänderung einführen.
[Image-API](https://docs.slint.dev/latest/docs/rust/slint/struct.Image),
[WGPU-Interop](https://docs.slint.dev/latest/docs/rust/slint/wgpu_30/).

## Gemeinsamer Raumzeitbezug

`packages/native-core/src/clock.rs` verarbeitet nun die zuvor verworfenen
`clock.reply`-Antworten des bestehenden Koordinators. Eine monotone lokale
Zeitbasis bleibt über Socket-Wiederverbindungen innerhalb des geöffneten Raums
erhalten. Der Raumkern startet nach Welcome fünf korrelierte Anfragen mit
150 ms Abstand; danach nutzt er den vorhandenen Fünfsekunden-Heartbeat. Der
kurze Anfangstimer gehört dem Socket-Select und endet mit ihm. Kein zusätzlicher
permanenter UI-Timer und keine abgetrennten Probejobs.

Die vier Zeitstempel liefern Offset und Roundtrip nach dem NTP-Grundprinzip.
Das ist ein Raumzeitmodell über das vorhandene WSS-Protokoll. `t1` ist auf dem
Wire ein ganzzahliger Millisekundenwert für eindeutige Echo-Zuordnung; die
tatsächliche hochauflösende Sendezeit bleibt lokal erhalten und geht in die
Berechnung ein. Empfangszeit wird vor JSON-/RTC-Verarbeitung erfasst. Nur eine
noch offene Anfrage im aktuellen Socket und der durch Welcome bestätigten
Serverepoche darf eine Messung liefern. Unaufgeforderte, doppelte, falsche oder
zu alte Antworten aktualisieren das Modell nicht.
[RFC 5905: Vier-Zeitstempel-Verfahren](https://www.rfc-editor.org/rfc/rfc5905#section-8).

Höchstens acht offene Anfragen und 120 Messungen, mit einem zweiminütigen
Messfenster beim nächsten erfolgreichen Eingang. Roundtrips über fünf Sekunden
werden verworfen. Messungen bis zehn Millisekunden über dem minimalen RTT gehen
in die Anpassung ein; Drift wird erst ab 30 Sekunden Messspanne geschätzt und
auf plausible ±1000 ppm begrenzt. Die geschätzte Unsicherheit kombiniert halben
minimalen RTT und Anpassungsrest. Ausgeschlossene langsame Antworten können
weder das Alter ausgewählter Daten auffrischen noch einen neuen Socket mit
alten Daten wieder freigeben.

Eine verwendbare Abbildung verlangt mindestens drei ausgewählte Messungen,
geschätzte Unsicherheit höchstens 50 ms, ein ausgewähltes Echo aus dem aktuellen
Socket und eine letzte ausgewählte Messung vor höchstens 15 Sekunden. Der
Aufrufer muss diese Gültigkeit bei der Zeitumrechnung erneut prüfen. Diagnose
und Oberfläche werden bei Antworten und im vorhandenen Heartbeat aktualisiert.
Ohne gültigen Bezug gibt `server_to_local` keine Ersatzzeit zurück.

Ein neuer Socket sperrt die alte Abbildung zunächst. Bei gleicher Serverepoche
können noch aktuelle Messungen nach einem neuen ausgewählten Echo wieder
verwendet werden; eine neue Serverepoche verwirft das alte Modell vollständig.
Neue Modell-IDs haben feste Referenzzeit und können in das bestehende
Original-Clock-Metadatenformat übernommen werden. Damit wird keine fortgesetzte
Aufnahme über einen Epochenwechsel behauptet. Die Systemuhr bleibt unberührt;
Kamera-/Mikrofon-, Codec- und Wiedergabeverzögerungen sind nicht gemessen.

Snapshot und Slint-Raumansicht zeigen Messzahl, Aktualität und geschätzte
Unsicherheit. Ohne ausdrücklich freigegebene Quelle bleiben Medienbereitschaft
und Prepare-Antwort negativ; die Freigabe allein bestätigt noch kein Geräteformat.
Der optionale Raumdispatch übernimmt diesen gültigen Bezug und dieselbe lokale
Zeitbasis für einen ausdrücklich bereitgestellten Recorderadapter.

## Raumdispatch zum Recorder

`packages/native-core/src/recording.rs` stellt einen schmalen typisierten
Recorderkanal bereit. `run_with_recorder` übergibt dem ausgewählten Adapter
Raum-/Teilnehmerbindung, monotone Zeitbasis und die bereits geprüfte Ablage.
Vier begrenzte Kontrollplätze für Prepare/Start/Stop/Interrupt und ein
zusammengefasster Watch-Snapshot; Datei- und Codecoperationen laufen außerhalb
des Signalisierungsactors. Die normale Anwendung verwendet `run_with_recorder`
mit einem zunächst gesperrten Quellenadapter. Es gibt keine dynamischen Plugins oder synthetischen Quellen
im normalen Produktfluss.

Raumbereitschaft setzt ausgewählte bereite Quelle, verfügbare Ablage, gültige
aktuelle Uhr und freien Recorder voraus. Ein Prepare wird erst nach dem
passenden tatsächlichen Workerstatus mit `prepared:true` bestätigt. Alte,
fremde oder zu spät eintreffende Updates können keinen anderen Take bestätigen.
Fehlgeschlagene Vorbereitung wird ausdrücklich abgelehnt. Doppelte Befehle
starten keinen zweiten Worker. Hostbefehle erhalten UUIDs; der bestehende
Koordinator bleibt die Berechtigungsinstanz. Der native Kern liest nun den
vollständigen Take einschließlich Start-/Stopzeit aus dem vorhandenen Protokoll.

Ein gestarteter Worker bleibt über Socket-Retries derselben Epoche erhalten.
Vorbereitung ohne Start wird bei Signalisierungsabbruch als unterbrochen
behandelt. Ein verlorener Stop kann aus dem authentifizierten wiederverbundenen
Raumzustand mit dessen ursprünglichem `stopAt` übernommen werden. Ein Take ohne
lokale aktive Vorbereitung wird beim Wiederöffnen nicht als neuer Capture
gestartet. Neue Serverepoche, fehlender Auftrag und Raumwechsel beenden den
aktiven Präfix als Teilbestand; alte Zeitmetadaten werden nicht umbenannt.

Der Recorder hält unabhängig vom Adapterfeldaufbau private Kopien der
Identitäts-, Profil- und Ablageeigentümer bis zum tatsächlichen Handlerende.
Raumwechsel/Shutdown signalisieren den Abbau sofort und warten auf den echten
Join. Auch ein abgebrochenes Close-Await verliert diesen Join nicht.
Überfüllte Kontrollqueue fordert den geordneten Abbau an. Der Adapter muss
seine Quellen und Medienworker besitzen und vor Rückkehr tatsächlich joinen;
ein synchron blockierter OS-Aufruf bleibt dabei weiterhin abzuwarten.

Nur `apps/native/examples/recording_room_probe.rs` injiziert die begrenzte,
zeitlich getaktete synthetische NV12-Quelle in den tatsächlichen Raumactor und
Windows-MFT-Worker. Eigener Loopback-Koordinator, ausschließlich neue Testablage:

```powershell
$env:CARGO_BUILD_JOBS = '2'
cargo build --workspace --all-features --bins --examples --locked --offline
node scripts/native-recording-room-smoke.mjs
```

Der Lauf prüft echte Authentifizierung/HTTP/WebSocket/Uhrantworten, bestätigtes Prepare,
Start/Stop, Chat während Capture, explizites Wiederöffnen eines fertigen Takes,
Socket-Retry, verlorenen Stop, Koordinatorneustart, Raumwechsel und Shutdown.
Nach Prozessende prüft der bestehende Archivtreiber den erneut geöffneten
Bestand; ein unabhängiger Webdecoder prüft MP4s, Bildzeiten und Grauwerte.
Ein Frame ist künstlich erzeugt und behält seinen geplanten monotonen
Zeitstempel. Der neue Quellenadapter wartet nicht auf freie Encoderkapazität;
Überlauf meldet einen Teilbestand. Das ist kein Sensor-,
Echtzeit-, Qualitätsprofil-, physischer Latenz- oder 2–4-Geräte-Nachweis.

Bei verlorener Stop-Nachricht kann der gesicherte Originalpräfix über den
beauftragten Stop hinausreichen. Der Abschlusszeitraum bleibt an die
Koordinatorzeit gebunden; eine spätere Timeline/Exportanbindung muss diesen
Zeitraum beschneiden. Der normale Slint-Fensterschluss mit aktiver realer Quelle
ist noch nicht bedient/geprüft. Audio-/Mehrquellenadapter sind angebunden; Vorschau vor Aufnahmestart
und physische Geräte-/Fenster-/Rechte-/Suspendabnahme bleiben offen.

## Explizite Windows-Kameraquelle

`video_source.rs` besitzt einen Quellen-Thread je Take und einen Startplatz mit
unabhängigem Stop-/Wake-Pfad. `media_recorder.rs` verbindet Kamera-/Audioquellen
mit Raumactor und gemeinsamem Aufnahmebesitzer. Eine synthetische Implementierung existiert nur im
separaten Raumprobetreiber. Positive Vorbereitung verlangt sowohl einen geöffneten,
konfigurierten Quellenpfad als auch den tatsächlich vorbereiteten Encoder/Schreiber.
Quellenfehler markieren die betroffene Spur als Teilbestand. Gesunde Quellen
laufen bis zum gemeinsamen Stop weiter; ein fehlender Stop erzeugt kein Fenster. Close/Drop warten auf den wirklichen Join; ein abgebrochenes
Await behält denselben Join. Ein gehaltener Provider darf keine Ablage freigeben.

In Slint zuerst Geräte anzeigen, eine Kamera wählen und ausdrücklich freigeben,
dann einen Raum öffnen. Die Kennung und Freigabe bleiben ausschließlich im
Arbeitsspeicher. Keine automatische Kamera, kein persistiertes Einverständnis.
Geräte-/Freigabeänderungen bleiben gesperrt, bis der tatsächliche Raumeigentümer
beendet ist, auch während Socket-Retry und Abbau. `Snapshot.sessionOpen` unterscheidet
diesen Eigentümer von einem weiterhin gespeicherten Raumzugang. Danach ist eine
neue Wahl möglich. Vorbereiten/Stop sind Hostaktionen; der Koordinator prüft sie
weiter. Ohne Freigabe/Ablage/aktueller Raumzeit gibt es keine Aufnahmebereitschaft.

Der Windows-Adapter öffnet nur die gewählte MF-Quelle, deaktiviert Konverter und
sucht höchstens 256 native Formate. Er verlangt progressive NV12-Bilder mit exakt
1280×720, 1920×1080 oder 3840×2160 bei 30 fps. Bitraten entsprechen dem Webclient:
8/20/50 Mbit/s. Nicht unterstützte Formate werden abgelehnt; kein automatischer
Auflösungs-, Framerate-, Geräte- oder Qualitätswechsel. Dies ist keine Liste
sämtlicher Kamerafähigkeiten und kein Nachweis von 4K-/Echtzeitleistung.

Ein asynchroner Source Reader hält höchstens eine Bildanforderung und einen
Callback-Bildplatz. Ein Lookahead-Bild bestimmt die Dauer aus dem nächsten echten
Zeitstempel; beim Stop hat das letzte Bild nominelle Dauer. Doppelte/rückläufige
Zeiten, spätere Discontinuity und Abstände über 2,5 Bildperioden führen zum
Teilbestand. Der erste Discontinuity-Marker darf den Streamanfang kennzeichnen.
`IMF2DBuffer` liefert eine begrenzte zusammenhängende NV12-Kopie; einfache Puffer
müssen exakt passen. Die Workerqueue bleibt auf 16 Bilder/16 MiB
begrenzt; Quellen-/Lookahead-/aktuelles Bild sowie OS-interne Puffer kommen hinzu.
Kein neuer UI-Renderloop und kein Leerlauf-Polltimer.

`MFSampleExtension_DeviceTimestamp` ist Pflicht. Ein mit höchstens 5 ms umrahmtes
`MFGetSystemTime` korreliert dessen QPC-/100-ns-Zeit mit dem unveränderten
Raumursprung. Fehlende, mehr als eine Sekunde alte oder über 5 ms zukünftige
Gerätezeiten werden abgelehnt; Ankunftszeit ersetzt sie nicht. Diese Grenze und
die Koordinator-Schätzunsicherheit sind keine physische A/V-Latenzmessung.
Beim Abbau werden neue Callbackdaten gesperrt, offene Anforderungen geflusht
(Callbackfrist zwei Sekunden), Quelle heruntergefahren und der Eigentümer gejoint.
Ein nicht zurückkehrender OS-/Treiberaufruf kann den echten Join weiter aufhalten;
eine Frist behauptet keine Freigabe.
[Asynchroner Source Reader](https://learn.microsoft.com/en-us/windows/win32/medfound/using-the-source-reader-in-asynchronous-mode),
[Flush](https://learn.microsoft.com/en-us/windows/win32/api/mfreadwrite/nf-mfreadwrite-imfsourcereader-flush),
[Gerätezeitstempel](https://learn.microsoft.com/en-us/windows/win32/medfound/mfsampleextension-devicetimestamp),
[Capture und Shutdown](https://learn.microsoft.com/en-us/windows/win32/medfound/audio-video-capture-in-media-foundation).

Sensorpfad nur implementiert/kompiliert: Kein Sensor geöffnet und keine reale
Aufnahme, Gerätefreigabe, Formatunterstützung, Hotplug-, Rechte-, Fenster- oder
Suspendprüfung behauptet. Audio, mehrere Quellen und lokale Aufnahmevorschau
sind unten beschrieben; der Kamera-Livepfad ist separat synthetisch angebunden.
Live-Audio/Bildschirm, Wiedergabe und physische Abnahme bleiben offen.

## Gemeinsamer Aufnahmebesitzer und F32-WAV-Worker

`media_take.rs` besitzt bis zu acht vorab festgelegte Spuren. Aufnahme-/Spur-IDs,
Raum, Teilnehmer, Labels/Formate und eingefrorene Koordinatorabbildung stehen
vor der ersten Vorbereitung fest. Ein eigener Dateieigentümer prüft/schreibt
diese Metadaten außerhalb des Raumactors und hält eine CaptureLease auch vor
dem ersten Medienpaket und zwischen Segmenten. Pro Spur läuft ein begrenzter
Writer. Erst nach allen tatsächlichen Joins endet die gemeinsame Lease und
die vorhandene Abschlussprüfung schreibt den einen unveränderlichen Abschluss.
Die Layoutgrenze ist ein Ressourcenbudget, keine Garantie für acht Echtzeitquellen.
Der normale Kamera-/Audio-Raumpfad verwendet diesen Besitzer für alle gewählten
Spuren; der separate alte Videotreiber behält seinen Einzelspurabschluss.

`audio_worker.rs` nimmt ausschließlich bereits erfasste, interleavte F32-Blöcke
an. 8–192 kHz und 1–8 Kanäle; höchstens 4096 Sampleframes pro Block, 64 wartende
Blöcke und 1 MiB PCM-Nutzdaten je Spur. Aktueller Block, Writer- und Betriebssystem-
puffer kommen hinzu. Start/Stop haben eigene Kontrollplätze. Live-Eingaben warten
nicht: Überlauf, NaN/Inf, unpassende Kanalanzahl, neue Clock-ID, falsche Rate,
Counterreset, doppelte oder fehlende Samplepositionen beenden nur diese Spur
mit ausdrücklichem Teilbestand. Kein stilles Auffüllen mit Nullen, Clipping,
Mixing, Resampling oder automatischer Formatwechsel.

`SampleClock` verlangt einen an den Startplan gebundenen Gerätecounter mit einem
bestätigten Zeitanker relativ zum exakten Raumursprung. Samplezero wird auf das
nächste Sample im nominalen Ratentakt gerundet (höchstens ein halbes Sample).
Weitere Positionen bleiben ausschließlich vom Gerätecounter abgeleitet; sie
werden nicht aus Callback-Ankunftszeiten oder Videozeiten erzeugt. Jede Quelle
kann eine eigene Rate und einen unabhängigen Counter besitzen. Vorerfasste
Samples werden am ersten Sample nach dem Start beschnitten. Samplepositionen
bleiben in WAV-Receipts erhalten, Rotation erfolgt nach zwei Sekunden im
Sampletakt, auch mitten in einem Eingangsblock. Kein physischer Geräteclock-/
A/V-Drift- oder Langzeit-Synchronnachweis und keine Driftkorrektur behauptet:
Der separate Windows-Adapter unten liefert und prüft Counter/QPC-Zuordnung;
der physische Nachweis bleibt offen.

Eine ausgefallene Audiospur schließt ihren angenommenen Präfix; gesunde Audio-
und Videowriter können bis zum gemeinsamen Stop weiterlaufen. Der Gesamtbestand
bleibt unvollständig, einzelne gesicherte Spuren bleiben unterscheidbar. Ein
falscher Start-/Stopplan oder Schließen ohne gültigen Stop erzeugt kein erfundenes
Abschlussfenster. Ein abgebrochenes Close bleibt am selben Join; Drop beendet und
joint Writer und Dateieigentümer. Vor dem Take-Close müssen Aufrufer ihre Quellen-
erzeuger stoppen/joinen. Der Kameraadapter tut dies; die synthetischen Mehrquellen-
erzeuger werden ebenfalls vollständig gejoint, auch nach Eingabefehlern.
Ein nicht zurückkehrender OS-/Dateiaufruf darf weiterhin den echten Join aufhalten.

Reproduzierbarer synthetischer Vertragstest:

```powershell
$env:CARGO_BUILD_JOBS = '2'
cargo build --workspace --all-features --bins --examples --offline --locked
node scripts/native-multisource-smoke.mjs
node scripts/native-recording-room-smoke.mjs
```

Der Mehrquellentreiber enthält ein synthetisches 320×180-NV12-Video, 44,1-kHz-
Stereo und 48-kHz-Mono mit verschiedenen Gerätecounter-Anfängen. Uhrantworten
und Quellen sind synthetisch/beschleunigt; Pull-Erzeuger warten auf Kapazität.
WAV wird unabhängig als RIFF/F32 gelesen, jedes Sample und jeder Kanal geprüft;
MP4 wird separat im Browser dekodiert. Eine frische Archivinstanz in einem anderen
Prozess prüft den Abschluss nach tatsächlichem Eigentümerende. Die Raumprobe
verwendet echte Koordinatoruhrantworten und inzwischen synthetisches Video sowie
zwei Audioquellen. Diese Nachweise bleiben von physischer Capture-/RTC-Parität getrennt.

WAV-Worker und Mehrquellenvertrag sind implementiert. Der separate Mikrofon-/WASAPI-
Captureadapter ist unten beschrieben; Audiofreigabe/-auswahl und Mehrquellenoberfläche
sind über media_recorder/source_choices eingebunden.
Standard bleibt Kamera gesperrt und kein Audiogerät wird geöffnet. Vorschau vor Aufnahmestart,
Rechte-/Hotplug-/Suspend-/Fensterprüfung und physische Abnahme bleiben offen.

## Windows-Mikrofonquelle und Gerätezeit

`audio_source.rs` besitzt einen eigenen Quellen-Thread. Nur `Microphone::selected`
mit einer explizit freigegebenen, flüchtigen Endpoint-ID kann die WASAPI-Fabrik
erzeugen; kein Standardgerät, Loopback oder automatische Enumeration. IDs erscheinen
weder in Debug/Serialisierung noch in Plattformfehlern (dort nur Schritt/HRESULT).
Der normale Slint-/Raumpfad ruft diese Fabrik ausschließlich nach expliziter
Mikrofonfreigabe beim Vorbereiten auf. Kein reales Mikrofon wurde für die
Implementierung oder Tests geöffnet.

`audio_source/windows.rs` öffnet ausschließlich einen aktiven Capture-Endpoint.
IAudioClient und IAudioCaptureClient bleiben auf demselben eigenen COM-Thread.
GetMixFormat bestimmt Rate/Kanäle und Sampledarstellung; erst nach tatsächlichem
Initialize/SetEventHandle/BufferSize/GetService erscheint `Prepared(format)`.
Der Aufrufer legt danach passende WAV-Metadaten an. Start verlangt denselben
Vorbereitungs-Token und einen Writer derselben Rate/Kanalanzahl. Vor dem geplanten
Start werden keine Audiopakete erfasst.

Shared Mode mit EVENTCALLBACK und Duration/Periodicity null. Kein appseitiges
Resampling, Mixing oder impliziter Fallback; Windows selbst kann im Shared Mode
Hardwareformat und Audioverarbeitung vom Engineformat unterscheiden.
Unterstützt sind 8–192 kHz, 1–8 Kanäle, Float32/64 sowie PCM8/16/24/32. PCM8 wird
unsigned, breiteres PCM mit Vorzeichen und bei Extensible linksbündigen gültigen
Bits gelesen. Ausgabe bleibt F32: Float64/PCM32 werden entsprechend auf dessen
Präzision gerundet. Keine Begrenzung endlicher Werte auf ±1; NaN/Inf oder nicht als
F32 darstellbare Float64-Werte werden abgelehnt. Kanalreihenfolge bleibt erhalten.

GetBuffer liefert die Position des ersten Sampleframes und dessen QPC-Zeit in
100-ns-Einheiten. Eine QPC-/Instant-Messklammer von höchstens 5 ms ordnet sie dem
exakten Raumursprung zu; Ankunftszeit ersetzt keinen fehlenden Gerätezeitstempel.
Diese Klammer kann bis 2,5 ms Ankerunsicherheit beitragen und ist kein physischer
Latenz-/A/V-Nachweis. Sampleclock wird einmal an den echten ersten Counter gebunden;
weitere Medienpositionen stammen aus dessen Sampledifferenzen. QPC muss vorwärts
laufen und zum nominalen Ratentakt passen (Sprungprüfung: 2 ms + 1000 ppm seit
Anker). Das ist eine Plausibilitätsgrenze, keine Driftkorrektur. Gerätezeit älter
als eine Sekunde oder mehr als 5 ms in der Zukunft, Nullzeit, TimestampError,
Counterlücke/-Reset, spätere Discontinuity und unbekannte Flags beenden die Spur.
Eine anfängliche Discontinuity ist erlaubt. SILENT ist ausdrücklich vom Treiber
bestätigte Stille; nur dafür werden Nullsamples geschrieben, nie für eine Lücke.

Endpointpuffer/-pakete sind auf höchstens eine Sekunde und 1 MiB Eingangsbytes
begrenzt. Die Konvertierung hält höchstens einen 4096-Sampleframe-Block, danach
greifen die begrenzten WAV-Eingänge. Ein voller Writer wartet nicht im Capturepfad.
GetBuffer/ReleaseBuffer wechseln auf demselben Thread, auch nach PCM-/Zeit-/
Queuefehlern; ein geliehener Puffer hat einen Rückgabeguard. Leerlauf wartet auf
Audio- und Stop-Kernelereignisse, ohne Pollingtimer; zwei Sekunden ohne Ereignis
oder mehr als 64 aufeinanderfolgende leere Ereignisse gelten als Fehler.
Auch die Entleerung ist nach Datenmenge und Paketanzahl begrenzt.

Shutdown weckt sowohl Start-/Zeitplan-Condvar als auch Windows-Ereigniswait.
Stop friert den Stream ein und übernimmt verbleibende gültige Puffer vor dem
Writerabschluss. Providerfehler werden im WAV-Worker nach dem angenommenen Präfix
bewahrt. Close bleibt bei Abbruch am selben tatsächlichen Join; Drop stoppt/joint
ebenfalls. Alle Quellen müssen vor `media_take::Take::close` oder dessen Drop
beendet sein. Ein blockierender Treiberaufruf kann den echten Join weiterhin
aufhalten; es gibt kein Detach oder falsche Bereitschaft nach Abbau.

```powershell
pwsh -File scripts/native-build.ps1 -Action Test
pwsh -File scripts/native-build.ps1
node scripts/native-audio-source-smoke.mjs
```

Diese Probe ersetzt den Plattformprovider ausschließlich im separaten Beispiel:
F32-Stereo 44,1 kHz und PCM24-Mono 48 kHz, verschiedene Counter/QPC-Anker,
synthetische Zeitstempel und beschleunigte Pull-Eingaben mit Kapazitätswarten.
Der produktive WASAPI-Pfad wartet dagegen nicht auf Writerkapazität. Benachbarte
kleine Eingangspakete teilen sich bei Rückstau einen vorhandenen Queueblock,
weiterhin höchstens 4096 Sampleframes je Block, 16 Blöcke/1 MiB Nutzdaten. Keine
Samples werden ergänzt oder entfernt; Start/Stop behalten ihre Reihenfolge. Sieben Fälle:
normaler Stop, ein fehlendes Sample, TimestampError, explizite Stille, Shutdown,
reine Vorbereitung und Drop. WAV wird unabhängig als RIFF/F32 gelesen und jeder
Wert geprüft; ein anderer Prozess öffnet den fertigen Bestand erneut. Dazu
kontrollierte COM-Puffer, echte Kernelereignisse und gehaltene Quellenjoins in
Unit-Tests. Kein Sensor-/Echtzeit-/Langzeit-/physischer Synchronnachweis, kein
Audio-Raumsignalisierung/RTC. Der zusätzliche Raumtest unten prüft die neue
Audioauswahl/-Einbindung. Die lokale Kamera-Aufnahmevorschau ist unten beschrieben.

API-Verträge: [GetBuffer und Sample-/QPC-Positionen](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nf-audioclient-iaudiocaptureclient-getbuffer),
[Ereignisbetrieb/Initialisierung](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nf-audioclient-iaudioclient-initialize),
[Mixformat](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nf-audioclient-iaudioclient-getmixformat),
[Pufferflags](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/ne-audioclient-_audclnt_bufferflags).

## Mehrere Quellen im Raum und in Slint

`source_choices.rs` hält bis zu acht explizite Freigaben nur im Arbeitsspeicher.
Keine Standardquelle, keine persistierte Geräte-ID. Kamera und Mikrofon einzeln
hinzufügen, Duplikate werden nicht erneut geöffnet; einzelne oder alle Quellen
können vor dem Raumöffnen gesperrt werden. Eine neue Geräteabfrage setzt die
Freigaben zurück. Die Oberfläche zeigt freundliche Namen, Aufnahme-/Raummetadaten
benutzen generische Spurbezeichnungen wie „Kamera 1“ und „Mikrofon 1“.
Die Layoutgrenze ist keine Garantie für acht gleichzeitige Echtzeitquellen.

Beim Öffnen eines Raums friert `media_recorder::factory` dessen Quellenlayout ein
und setzt unter demselben Mutex eine tatsächliche Freigabesperre. Hinzufügen,
Entfernen, Sperren und Listenrefresh können diese Sperre auch bei einem noch
veralteten UI-Snapshot nicht umgehen. Sie endet erst mit dem tatsächlichen
Raumeigentümer, nach allen Quellen-/Writer-Joins. Socket-Retry und langsamer
Abbau geben sie nicht frei. Die sichtbare sessionOpen-/Busy-Sperre bleibt zusätzlich.
Die Freigaben gelten für diese Anwendungssitzung, nach Appneustart ist alles gesperrt.

`media_recorder.rs` ersetzt den einzelnen Kameraadapter. Für Audio startet er
zunächst ausschließlich den freigegebenen Format-/Quellenadapter. Sobald alle
Audioformate tatsächlich verhandelt sind, legt der gemeinsame Aufnahmebesitzer
alle Video-/WAV-Spuren mit festen IDs an. Der Vorbereitungsfuture bleibt direkt
im Besitzer; kein abgekoppelter Vorbereitungsjob. Videoquellen öffnen erst mit
ihren vorhandenen Writern. Positive Prepare-Antwort verlangt alle tatsächlichen
Quellen- und Writerbereitschaften. Reine Audioräume benötigen keinen Videowriter.
Start bindet denselben Plan/Token und alle zugehörigen Eingänge.

Vorbereitungsfehler verhindern den Start. Fehler während der Aufnahme markieren
nur die betroffene Spur und stoppen deren Quelle; gesunde Spuren laufen weiter.
Ein hängender fehlgeschlagener Provider wird weiterhin besessen, ohne den Empfang
des Stop-/Shutdown-Signals für gesunde Quellen zu blockieren. Der gemeinsame
bestätigte Stop bleibt als tatsächliches Abschlussfenster erhalten; ausgefallene
Spuren bleiben partial/failed. Fallen alle Quellen aus, bleibt der gemeinsame
Aufnahmeauftrag bis zum Host-Stop oder Raumende bedienbar; Quellenfehler nehmen
dem Host nicht die Stop-Schaltfläche. Fehlt der gemeinsame Stop, entsteht kein Fenster.

Vor dem ersten Quellenjoin werden alle Stop-Signale gesetzt. Danach folgen alle
tatsächlichen Quellenjoins, erst dann Writer/Dateieigentümer und Abschlussprüfung.
Ein abgebrochener Finish-Aufruf behält Quellenjoins und ersten Stopplan; Drop hält
dieselbe Reihenfolge ein. Auch Stop/Shutdown während noch fehlender Quellenbereitschaft
ist bedienbar und sendet keinen verspäteten positiven Prepare-ACK.

Fortschritt wird bei Phasenwechseln und bestätigten Segmenten publiziert, ohne
Bild-/Sampletakt in UI oder Raumsignalisierung. savedSeconds stammen aus Receipts,
Quelle/Writerfehler bleiben pro Spur sichtbar. Ein geordneter Writer-Stop allein
genügt nicht für die sichtbare Anzeige „vollständig“: `media_take::Take::statuses`
prüft zusätzlich den frischen Report auf Spur-/Bytemengen und Zeitabdeckung.
Ein später oder zu kurzer Track wird dadurch partial, gesunde Tracks bleiben saved.
Der unveränderliche Completion-Eintrag beschreibt die Writerabschlüsse; der frisch
geprüfte Report entscheidet die Gesamtvollständigkeit, die sichtbaren Statuswerte
berücksichtigen zusätzlich diese Prüfung.

```powershell
$env:CARGO_BUILD_JOBS = '2'
cargo build --workspace --all-features --bins --examples --offline --locked
node scripts/native-recording-room-smoke.mjs
node scripts/native-audio-source-smoke.mjs
node scripts/native-capture-transfer-smoke.mjs
# Eigenes Testfenster, ausschließlich synthetische Geräteeinträge und Zustände:
target/debug/examples/ui_smoke.exe work/<neuer-ui-pruefordner>
```

Der Raumtest verwendet echte lokale HTTP-/WebSocket-Authentifizierung und
Koordinatoruhrantworten, ein getaktetes synthetisches 320×180-Video sowie 44,1-kHz-
Stereo und 48-kHz-Mono mit unterschiedlichen Samplecountern/QPC-Ankern. Keine
Kapazitätswartezeit in diesen getakteten Quellen. Normaler Stop, Retry, verlorener
Stop, neue Serverepoche, Raumwechsel und Shutdown werden mit allen drei Spuren
geprüft; zusätzlich reiner Audioraum, einzelne Audio-Counterlücke, Totalausfall
beider Audioquellen mit weiterhin bedienbarem Host-Stop und Shutdown
bei noch unvorbereiteter Audioquelle. Archivprüfung in einem anderen Prozess,
unabhängige MP4-Dekodierung und jeder WAV-Kanalwert. Das sind keine echten Geräte-
oder TLS-/Echtzeit-/Drift-/Viergerätebelege. Der vollständige Originaltransfer
frischer MP4-/WAV-Aufnahmen wird zusätzlich in der unten beschriebenen
gemischten Aufnahme-/Transferprobe geprüft.

## Lokale Aufnahmevorschau

`preview.rs` hält genau ein austauschbares Thumbnail der ersten freigegebenen
Kamera des festen Raumlayouts. `video_source::Observer` liest die vom bestehenden
Quellenbesitzer bereits validierten NV12-Bilder. Er öffnet kein Gerät und erzeugt
keinen zweiten Capture-/Encoderpfad. Vorschau startet erst mit der Aufnahme,
nicht bereits beim Freigeben oder Raumbeitritt. Andere Kameras werden weiter als
getrennte Originale aufgenommen, ohne abwechselnd dieselbe Vorschau zu überschreiben.

Höchstens 320×180 RGB-Pixel und fünf Konvertierungen je Quellsekunde; keine
vollaufgelöste Bildkopie. Die Zeitdrossel bleibt über Pause/Fortsetzen erhalten.
Ausgelastete Vorschauempfänger verwerfen Vorschaubilder ohne Kapazitätswarten;
der Originalwriter behält seine bisherigen Zeit-/Fehler-/Queueverträge. Ein
Notify-Permit fasst Änderungen zusammen, ohne Timer oder Rückstau pro Bild.
Konvertierung erfolgt außerhalb des kurzen Zustandslocks. Stop, Fehler und
Quellenende räumen das Bild auf, auch während ein tatsächlicher Quellenjoin
noch gehalten ist. Quellen-ID und Änderungsrevision verhindern spätes Publizieren
nach Pause/Stop oder aus einer alten Quelle in die nächste Aufnahme.

Nur explizite MF-Angaben für BT.601/BT.709 und vollen/begrenzten Pegelbereich
wählen die entsprechende 8-Bit-Farbumrechnung. Unbekannte/unvollständige Angaben
ergeben eine ausdrücklich gekennzeichnete Schwarzweißvorschau aus der Y-Ebene.
Die NV12-Originale und Encodereinstellungen bleiben unverändert. Kein neuer
physischer Farb-/HDR-/Timingnachweis.
[MF-Farbmatrix](https://learn.microsoft.com/en-us/windows/win32/medfound/mf-mt-yuv-matrix-attribute),
[MF-Pegelbereich](https://learn.microsoft.com/en-us/windows/win32/medfound/mf-mt-video-nominal-range-attribute).

`preview_ui.rs` stellt höchstens einen UI-Callback an und liest bei dessen
Ausführung den neuesten Zustand. Nur im Slint-Thread entstehen Image und kleiner
Pixelpuffer. Die normale Oberfläche bietet Pause/Fortsetzen der Vorschau, ohne
die Aufnahme zu stoppen, und löscht die Image-Eigenschaft beim Quellenende.
Der Bridge-Future gehört dem vorhandenen Session-Thread; Fensterschluss sperrt
den Vorschau-Hub und wartet anschließend weiterhin auf den normalen Raum-/
Quellen-/Writerabbau. Kein zusätzlicher permanenter Worker.
[Slint-Image und Threadgrenze](https://docs.slint.dev/latest/docs/rust/slint/struct.Image).

Die Raumprobe beobachtet kleine Vorschau-Metadaten mit einem Referenzpixel,
keine Bildpuffer auf stdout. Sie prüft Pixel gegen denselben synthetischen NV12-Originaleingang,
Bildgrößen, Drosselung, Pause/Fortsetzen bei weiterlaufender Originalaufnahme
und leere Vorschau nach Stop/Shutdown. Das bestehende Winit-Testfenster prüft
den tatsächlichen asynchronen UI-Bridge, RGB-Bildinhalt, Schaltflächen und
Löschen nach Shutdown. Vorschau vor Aufnahmestart, Auswahl einer anderen
Vorschaukamera während der Aufnahme bleiben offen. Der folgende Livepfad nutzt
dieselbe Capturequelle; sein eigener Encoder verändert keine Originaldateien.

## Windows-Kameraempfang mit begrenzter Anzeige

Der normale Raumadapter empfängt unabhängig von Aufnahmefreigaben und Ablage
bis zu drei Kameratracks. Der Kameraslot bietet H.264 Baseline, RTP-Takt 90 kHz,
Packetization-Mode 1 und PLI an; bei eigener Kamerafreigabe wird er Sendrecv.
Audio und Bildschirm bleiben getrennte Slots. Bildschirmempfang, VP8/VP9/AV1,
Main-/High-Profil und andere Plattformdekoder sind damit nicht implementiert.
Je Peerlink wird derzeit ein Kameratrack angenommen; ein neuer Track nach dessen
endgültigem Ende benötigt einen Linkneuaufbau.

`h264_receive.rs` setzt Single-NAL, STAP-A und FU-A zu vollständigen Annex-B-
Access-Units zusammen. Sequenzumlauf wird berücksichtigt; Duplikate/verspätete
Pakete werden ignoriert. Lücken, unvollständige Fragmente oder fehlende Marker
verwerfen die Abhängigkeiten bis zum nächsten IDR. SPS/PPS werden begrenzt
gespeichert und jedem IDR vorangestellt. Ein schmaler Baseline-SPS-Leser prüft
progressive 4:2:0-Bilder und die kodierte Größe bis 1280×720 vor dem OS-Dekoder;
nur unterer/rechter Beschnitt. Je SPS/PPS höchstens 4096 Bytes, je Access-Unit
höchstens 1 MiB. Bei fehlendem Schlüsselbild höchstens ein PLI je Sekunde mit
250-ms-Wartelimit; keine NACK-/Reordering-/FEC-Recovery zugesichert.

Der Raum hält drei Access-Units je Quelle, zusammen höchstens 9 MiB Queue-
Nutzbytes. Überlauf leert die betroffene Queue und verlangt ein Schlüsselbild;
der Producer wartet auf keine Dekoderkapazität. Ein Dekodierdurchlauf entnimmt
höchstens ein Bild je Quelle. Vor der Dekodierung in dieser eigenen Queue
älter als 250 ms gewordene Bilder werden verworfen. Das ist keine Ende-zu-Ende-
Latenzmessung. Assemblierung, aktuell entnommene Bilder, Allokationsreserve,
Dekoder-/Bibliotheks-/Treiberpuffer und Slint-Bildkopien kommen hinzu.

Ein gemeinsam besessener blockierender Raumjob hält bis zu drei synchrone
Microsoft-H.264-MFTs auf demselben COM-Thread. Begrenzte Dekoder-Workerzahl 2,
Low-Latency-Modus und Größenattribute; zusätzlich eigene SPS-/Ausgabeprüfung.
Der Eingangstyp wird erst mit der geprüften SPS-Bildgröße gesetzt. Jedes IDR
startet derzeit den betroffenen MFT neu. Die Anzeigedrosselung gehört weiterhin
zur Quelle und bleibt auch über Dekodierepochwechsel erhalten.
Keine DXGI-/Hardwareauswahl oder neuer Capturepfad. MFT-Formatwechsel werden
für NV12 angenommen, Ausgabeanforderungen und Bufferlängen auf 4 MiB begrenzt.
Zeilenpadding und bestätigter unterer/rechter Beschnitt werden vor der
Vorschaurechnung entfernt. Nur explizite BT.601-/BT.709-Matrix mit vollem oder
begrenztem Bereich führt zu Farbumrechnung; ohne diese Angaben Schwarzweiß.
Die MFT-Samplezeit ist nur ein monotoner Verarbeitungshinweis, keine A/V-Uhr.

Slint erhält je Quelle nur das neueste RGB-Bild bis 320×180 und zehn neue
Bilder/s. Maximal 518.400 RGB-Nutzbytes für die drei aktuellen Hub-Bilder;
gehaltene Snapshots und UI-Kopien kommen hinzu. Ein vorgemerkter UI-Callback
liest den aktuellen Zustand und erstellt Slint-Images erst im UI-Thread.
Pause leert Queue und Bilder. Stream-ID, Ausgaberevision und ein zusätzlicher
Dekodierepoch sperren späte Ergebnisse nach Verlust, Überlauf oder Quellenwechsel.
Der Job wartet bei leerer Queue auf eine Condition-Variable mit einer Sekunde
Schutzweckung. Raumende weckt ihn und erwartet die tatsächliche MFT-/COM-Freigabe
vor der Identitätsfreigabe. Ein Dekoderfehler betrifft nur dessen Kamera;
Pause/Fortsetzen versucht sie ausdrücklich neu, Datei-/Steuerkanäle bleiben aktiv.
Neue Räume zeigen Kameras wieder an; diese Einstellung ist nicht gespeichert.
Die Kachel bezeichnet ihr Bild ausdrücklich als zuletzt empfangenes Bild.
Ihr Name stammt aus dem Raumzustand und wird anhand der Teilnehmer-ID zugeordnet,
auch bei umsortierter Liste, gleichen Namen oder neuer RTC-Verbindung.
Namens-/Verbindungsänderungen aktualisieren vorhandene Kacheln auch während
einer Pause und behalten dabei die Slint-Bildpuffer. Ohne Namenszuordnung steht
„Teilnehmer“, bei gemeldeter Trennung zusätzlich „getrennt“. Raumende leert die
Namenszuordnung; neue Bilder lesen den zuletzt bekannten Raumzustand.

`node scripts/native-video-receive-smoke.mjs` nutzt nach dem nativen Build den
tatsächlichen Vue-/Koordinator-/RTP-/Microsoft-Dekoderpfad mit synthetischen
Canvas-Kameras. `video_receive_room_probe` beobachtet die echten Bildausgaben;
kein physischer Sensor, Lautsprecher oder Originalarchiv wird geöffnet.
Mit `--av` hält die Webquelle zusätzlich das erste synthetische 440-Hz-Mikrofon.
Der native Probetreiber schaltet Audio erst auf ausdrücklichen Testbefehl zu
und verwendet ausschließlich einen mit 20-ms-Quanten getakteten Speicher-Ausgang.
Er beobachtet den normalen Opus-Dekoder/Mixer und die H.264-MFTs gemeinsam.
Die Probe verlangt Fortschritt beider Medien, unabhängige Pause, Weiterlauf des
jeweils anderen Mediums bei gezieltem Dekoder-/Ausgabefehler, ausdrückliche
Wiederaufnahme, RTC-Neuaufbau, tatsächliche Abschlüsse und stumme Raumwiederöffnung.
Gleichzeitiger Empfang bedeutet hier noch keine gemessene A/V-Synchronität.
Physische Bildqualität, A/V-Synchronität, Latenz, Last/Wärme, vier Geräte,
Langlauf, GPU-Pfad und Suspend bleiben eigene Abnahmegates.

Primärquellen: [RFC 6184](https://www.rfc-editor.org/rfc/rfc6184.html),
[H.264-SPS-Syntax](https://www.itu.int/rec/T-REC-H.264),
[Microsoft-H.264-Dekoder](https://learn.microsoft.com/en-us/windows/win32/medfound/h-264-video-decoder),
[MFT-Verarbeitung](https://learn.microsoft.com/en-us/windows/win32/medfound/basic-mft-processing-model),
[Dekoder-Workerzahl](https://learn.microsoft.com/en-us/windows/win32/medfound/codecapi-avdecnumworkerthreads),
[Low-Latency-Variant-Typ](https://learn.microsoft.com/en-us/windows/win32/medfound/codecapi-avlowlatencymode).

## Raumaudio und Desktop-Ausgang

Windows und macOS öffnen den ausgewählten Ausgang und verwenden ohne Auswahl
die Systemausgabe. Die Geräteliste erhält die Auswahl anhand der Gerätekennung.
Das Menü **Audio** erlaubt auch im laufenden Raum den Wechsel und das Aktualisieren
der Ausgänge. Beim Wechsel wird die alte Ausgabe vollständig geschlossen. Danach
öffnet der Raum die aktuelle Auswahl und zeigt den aktiven Ausgang oder den Fehler.
Die RTC-Quellen und die Originalaufnahme laufen weiter.

Bei Systemausgabe folgt Windows einem neuen Standard nach einer Endpunktmeldung.
macOS prüft den aktuellen Systemausgang in kurzen Abständen und bindet ihn erneut.
Fällt ein ausdrücklich gewählter Ausgang aus, wird die Ausgabe stumm und der Fehler
angezeigt. Der Audiomedienslot bietet Opus-Empfang an und wird bei gleichzeitig
freigegebenem Mikrofon zu Sendrecv. [Windows-Endpunktmeldungen](https://learn.microsoft.com/en-us/windows/win32/coreaudio/stream-routing-implementation-considerations)

Der RTC-Treiber leert den eingehenden Track auch bei stummer Ausgabe. Nur
Opus mit 48-kHz-RTP-Takt und SDP-Kanalzahl 2 wird angenommen. Ein Raum hält bis
zu drei Quellen mit je einem eingehenden Audiotrack pro Peerlink. Nach dessen
endgültigem Ende benötigt ein neuer Track derzeit einen Linkneuaufbau. Je Quelle
höchstens zehn Pakete à 4096 Bytes; der Producer wartet
auf keine Ausgabekapazität. Volle Queues verlieren ihren alten Livepräfix.
In der eigenen Queue länger als 200 ms wartende Pakete werden vor der Dekodierung
verworfen; dies misst keine Netz-/Treiberpuffer- oder akustische Latenz. Quellen-IDs,
Ausgaberevisionen und die aktuelle Peerliste sperren alte Quellen und bereits
dekodierte Restwerte beim nächsten Ausgabequantum. Socketabbau leert diese
Quellen vor dem tatsächlichen RTC-Join.

Ein gemeinsamer Ausgabethread besitzt bis zu drei libopus-Dekoder. Jeder
dekodiert höchstens 120 ms/5760 Sampleframes auf Stereo-F32; deren Kanalmittel
wird nur für diese Liveausgabe verwendet. Pro Peer höchstens 9648 Mono-Samples
(9600 plus 48 Filterhistorie), zusammen höchstens 115.776 PCM-Nutzbytes.
Höchstens 82 Ankunftsintervalle je Quelle begrenzen auch die Altersmetadaten.
Vor weiterer Aufnahme und vor Ausgabe werden mehr als 200 ms alte PCM-Intervalle
einschließlich Filterhistorie entfernt; frische Einzelpakete erhalten alte Werte
nicht am Leben. PCM-Überlauf behält den jüngsten begrenzten Bestand und setzt die
Ausgabefilterposition zurück. Durchgängig dekodierte Pakete behalten dabei ihren
Opus-Zustand. Duplikate/verspätete Sequenzen werden verworfen; Paketlücken und
RTP-Zeitsprünge starten weiterhin den betroffenen Dekoder mit leerem Vorpuffer neu.

`playout.rs` hält einen adaptiven Reserve-Zielwert von 40–120 ms, aufgerundet in
10-ms-Schritten. Grundlage sind 40 ms plus viermal geglättete Ankunftsabweichung
mit der Glättungsformel aus [RFC 3550, 6.4.1](https://www.rfc-editor.org/rfc/rfc3550.html#section-6.4.1),
angewandt auf durchgängig akzeptierte Pakete dieses Dekoders. Die 48-kHz-RTP-
Zeitbasis ist unabhängig von der ursprünglichen Aufnahmerate. Bei Unterlauf
steigt der Reserveboden um 20 ms; nach zehn Sekunden abgespielter Werte sinkt
er um 10 ms. Vor Start/Wiederanlauf wartet die Quelle auf Reserve, angefordertes
Ausgabequantum und Filterhistorie, begrenzt auf die absolute PCM-Kapazität.
Große Ausgabequanten können deshalb die tatsächlich mögliche Reserve verkürzen.
Unterlauf erzeugt für diese Quelle ein stilles Quantum und erneutes Vorpuffern.
Das fügt absichtlich Anlauflatenz hinzu; Transportstillstand verlangt neue Pakete.

Die gemittelte Pufferabweichung regelt langsam die Zahl verbrauchter Quellsamples
je Ausgabesample, begrenzt auf 0,999–1,001. Ein einmal gemeinsam aufgebauter
49-Tap-/65-Phasen-Blackman-Sinc mit interpolierten Phasen verarbeitet diese
Bruchteilspositionen. Grenzfrequenz 23,04 kHz, 24 Samples Signalverzögerung;
12.740 Koeffizienten-Nutzbytes im Prozess. Die Filterberechnung stammt aus dem
bisherigen Sendepfad; dessen Parameter und Originalwerte bleiben erhalten.
Mischung mittelt die im Quantum tatsächlich spielenden Quellen und begrenzt
auf ±1. Der maximale Mischblock und seine Quellenzähler benötigen 48.000 Nutzbytes;
Dekoderscratch, aktuelles Paket, aktuelle Monowerte, Metadaten, Allokationen und
Bibliotheks-/Treiberpuffer kommen hinzu. PLC/FEC, Reordering, gemeinsame A/V-Uhr,
physische Latenz-/Akustikabnahme und globale Echtzeit-/Speichergarantie bleiben offen.

WASAPI rendert auf demselben besitzenden COM-Thread in Shared/Event-Modus:
48-kHz-Stereo-F32 mit Windows-Kanal-/Abtastratenkonvertierung, 100 ms angefordert,
tatsächlicher Endpunktpuffer höchstens 200 ms. Keine Änderung von Originalraten
oder -werten. Verfügbare Frames stammen aus GetBufferSize minus GetCurrentPadding;
GetBuffer/ReleaseBuffer wechseln auf diesem Thread. Stoppereignis unterbricht
das Warten; Stop/Reset und COM-Freigaben gehen dem echten Threadjoin voraus.
Vor dem ersten Einschalten und nach dem tatsächlichen Ausgabejoin gibt es
keinen Ausgabethread oder Ausgabetimer; eine stumme Quelle löst keine
Geräteabfrage aus. Kein automatischer Gerätewechsel bei Verlust; Fehler
schaltet die Ausgabe aus, ein erneutes Einschalten versucht den aktuellen
Kommunikationsstandard. Bereits an Windows übergebene Samples können bis zum
Stop noch hörbar sein; dies ist noch nicht physisch gemessen.

Fehler eines Dekoders betreffen dessen Quelle; ein Ausgabefehler beendet die
lokale Ausgabe. Datei-/Steuerkanäle und Originale behalten ihren Lebenszyklus.
Schnelles Stumm-/Einschalten ersetzt auch dann die alte Revision, wenn der
Supervisor den stummen Zwischenzustand nicht gesehen hat. Raumende signalisiert
den Ausgabestopp vor dem Warten auf Recorder-Joins und wartet vor Freigabe der
Raumidentität auf den tatsächlichen Ausgabejoin. Abgebrochenes Await behält
diesen Besitzer. Ein unbestätigter Adapterabbau hält die Raumidentität gesperrt.

Nach dem Windows-Build prüft `node scripts/native-playback-room-smoke.mjs`
den tatsächlichen Web-/Koordinator-/RTP-/Dekoder-/Mischpfad in beiden SDP-Rollen
mit synthetischer Ausgabe. `playback_room_probe` öffnet keinen physischen
Renderendpunkt. Die normalen WASAPI-Aufrufe sind kompiliert, der Renderpuffervertrag
zusätzlich mit einer echten COM-Testimplementierung geprüft; keine physische
Hör-, Geräte-, Rechte-, Hotplug-, Suspend- oder Wärmeabnahme daraus ableiten.
Weitere Ergebnisse im Prüfstand.

Primärquellen: [WASAPI-Rendering](https://learn.microsoft.com/en-us/windows/win32/coreaudio/rendering-a-stream),
[Shared-/Event-/Konvertierungsflags](https://learn.microsoft.com/en-us/windows/win32/coreaudio/audclnt-streamflags-xxx-constants),
[GetCurrentPadding](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nf-audioclient-iaudioclient-getcurrentpadding),
[Opus-RTP/SDP](https://www.rfc-editor.org/rfc/rfc7587.html) und
[webrtc 0.21.1](https://docs.rs/webrtc/0.21.1/webrtc/).

## Gemeinsame Senderzeit im nativen Empfang

Der gemeinsame Empfangskern führt jetzt optional senderseitige Zeitmetadaten:
`media_clock.rs` ordnet Opus-RTP mit 48 kHz und H.264-RTP mit 90 kHz den
RTP-/NTP-Paaren aus RTCP-Senderberichten zu. Das ist eine Grundlage für spätere
A/V-Planung; Audiomischer, Windows-Ausgabepuffer und Bildanzeige verwenden diese
Metadaten noch nicht zur gemeinsamen Ausgabe. Die MFT-Zeitstempel bleiben
monotone Verarbeitungshinweise. Browser-/Native-Sender müssen ihre Berichte
selbst korrekt auf ihre Quellenzeit beziehen; diese Zuordnung wird nicht als
physische Capturezeit oder Netz-/Gerätelatenz ausgegeben.

Ein Mapper gehört genau einem codec-/SSRC-geprüften Empfangstrack. Zwei
vorwärts laufende Senderberichte mit mindestens 250 ms Abstand sind nötig.
Ihre nominale RTP-Rate muss innerhalb einer Schutzschwelle von 50 ms plus
2000 ppm über dem Berichtsintervall liegen; das ist keine Driftmessung oder
nachgeführte Uhr. Berichte vor dem ersten geprüften RTP-Paket oder für fremde
SSRCs, Duplikate und rückwärts eintreffende Berichte erzeugen keine neue
Zuordnung. Schritte starten ein neues vorläufiges Berichtspaar. Ohne CNAME,
bei mehr als zehn Sekunden seit dem letzten Anker oder mehr als zehn Sekunden
RTP-Abstand zum Anker bleibt die Metadatenzeit leer. NTP wird als 32.32-Wert
modular gerechnet, ohne Umwandlung in eine lokale Kalenderzeit. Verschiedene
RTP-Zufallsbasen und der NTP-Era-Umlauf lassen sich damit vergleichen.

Vergleichbar sind Zeiten nur innerhalb desselben tatsächlichen Peerlinks und
derselben SDES-CNAME. Der Mapper behält ausschließlich ihren SHA-256-Wert;
bei CNAME-Wechsel verwirft er den bisherigen Anker. Ein neuer Link bekommt eine
neue lokale Clock-ID. Audio- und Videoübergaben behalten ihre bisherigen
Quellen-/Revisions-/Epochenzäune und tragen optional `SenderTime` am Paket
beziehungsweise an der Access-Unit. Ein kleiner Zustand je Quelle zählt
zugeordnete/nicht zugeordnete angenommene Medieneinheiten und die zuletzt
angenommene Zuordnung. Pause, Fehler und Quellenentfernung löschen diese letzte
Zuordnung; eine leere Metadatenzeit ersetzt keine gültige Aufnahmezeit.
Die Metadaten kommen zu den bisherigen Nutzlastbudgets hinzu.

`rtcp_timing.rs` liegt nach den vorhandenen Report-/NACK-/TWCC-Interzeptoren.
Er gibt höchstens acht relevante RTCP-Pakete je Ereignis weiter, darunter
höchstens acht SDES-Chunks mit je einem CNAME bis 255 Bytes. Andere SDES-Felder,
Reportblöcke und Erweiterungen gelangen nicht in diesen Anwendungspfad.
Ein-/Ausgang des Abgriffs halten jeweils höchstens acht TaggedPackets;
RTP und ausgehende Pakete bleiben inhaltlich gleich. Die reservierten leeren
RTCP-Attributträger der Bibliothek bleiben erhalten. Kein zusätzlicher Timer,
Senderbericht oder Koordinator-/UI-Datenstrom. Die bestehenden Bibliotheks-,
Treiber- und Codecqueues sind davon getrennt.

Primärquellen: [RFC 3550, Zeitstempel und Senderberichte](https://www.rfc-editor.org/rfc/rfc3550.html#section-6.4.1),
[webrtc 0.21.1 RTCP-Verarbeitung](https://docs.rs/crate/webrtc/0.21.1/source/examples/rtcp-processing/rtcp-processing.rs).

## Erfassungszeit in nativen Senderberichten

Die nativen RTP-Schreiber und RTCP-Senderberichte verwenden dieselben nominalen
Erfassungspositionen. `SessionClock` hält dafür einmal je geöffnetem Raum einen
monotonen Ursprung, eine einmal aus Systemzeit/Instant korrelierte NTP-Referenz
und einen zufälligen CNAME. Koordinator-/Socketersatz und neue Takes verändern
diese Referenz nicht. Eine Raumwiederöffnung bekommt eine neue Referenz/Kennung.
Die NTP-Referenz wird danach monoton fortgeschrieben; spätere Änderungen der
Systemzeit verschieben die Medien nicht. Daraus folgt keine gemessene UTC- oder
Hardwareuhrgenauigkeit. Die bereits korrelierten Gerätepositionen, Originalformate
und Originalmetadaten bleiben erhalten.

Je tatsächlichem Link gibt es höchstens zwei feste SSRC-/Raten-/Zufallsbasis-
Einträge für freigegebenes Opus und Kameravideo. Dieselben Zufallsbasen gelangen
in die RTP-Schreiber und in `outgoing_timing.rs`. Audio nutzt absolute
48-kHz-Samplepositionen, Video die bisherigen Mikrosekundenpositionen mit
90-kHz-Quantisierung. Ein konfigurierter, tatsächlich gebundener Sender bekommt
im bestehenden SR das RTP-/NTP-Paar für denselben monotonen Berichtszeitpunkt;
das ist ausdrücklich nicht der Zeitstempel des zuletzt geschriebenen Pakets.
Unbekannte SSRCs, abgemeldete Sender und falsche Taktraten werden nicht umgeordnet.

Die Korrektur liegt auf Slot 10500 vor dem SenderReport-Interzeptor (11000)
in Richtung Netz: Der Schreibpfad läuft in umgekehrter Slotreihenfolge, auch für
von der Bibliothek erzeugte Berichte. Deren Timer, Paket-/Oktettzähler,
Empfangsreportblöcke und Erweiterungen bleiben erhalten. Ein vorhandener SDES-
Chunk erhält den passenden CNAME, fehlende Chunks werden in höchstens einem
zusätzlichen SDES-Paket mit höchstens zwei Quellen ergänzt. Derselbe zufällige
CNAME steht im SDP beider Medien. Keine personenbezogenen SDES-Daten, zusätzlichen
Reporttimer, Capture-Callbacks, Threads, Locks oder Koordinator-/UI-Nachrichten.
Die Interzeptorqueues sind auf je acht TaggedPackets begrenzt; RTP-Inhalte und
reservierte leere Attributträger werden durchgereicht. Die generische öffentliche
Transport-API ohne Erfassungsuhr behält den Bibliotheksstandard für ihre Probes.

Gezielte Prüfungen zeigen den bisherigen Fehler mit 40/220 ms unterschiedlichen
Schreibverzögerungen und prüfen die korrigierte Zuordnung samt Zählern und
NTP-/RTP-Umläufen. Ein echter Loopback-ICE/DTLS/SRTP/SRTCP-Test empfängt in beiden
SDP-Rollen jeweils zwei Berichte und CNAME für beide Medien, obwohl die Pakete
für denselben nominalen Erfassungszeitpunkt 180 ms auseinander geschrieben werden.
Die frühere pauschale 25-µs-Grenze war für diese Ganzzahlquantisierung zu eng:
Ein deterministischer Lauf desselben Senders/Empfangsmappers ergibt bei gleichem
Erfassungszeitpunkt 30 µs nach Ganzzahlumrechnung (rationales Gegenbeispiel:
30,555296689 µs). Bei unabhängigen Berichtsphasen lautet der Fehler je Medium
`(Berichtsbruchteil - Erfassungsbruchteil) / Taktrate`; der bekannte
Erfassungsbruchteil bestimmt ein eigenes Prüfintervall. Zwei NTP-LSBs decken
die Festkommarundungen ab. Der Test prüft nun außerdem jedes empfangene
NTP-/RTP-Paar exakt gegen denselben Raumursprung und die Mapperdifferenz gegen
die unabhängig aus den empfangenen Feldern zurückgerechnete Zeit. Ein falscher
RTP-Tick, ein anderer Uhrbezug und die bekannten 40/220-ms-Schreibzeitfehler
bleiben gezielt abgewiesen. Der Produktcode wurde dafür nicht geändert.
Der frühere einmalige Ausfall hatte keinen protokollierten Zahlenwert; seine
exakte Ursache lässt sich deshalb nicht rückwirkend beweisen.
Keine realen Sensoren, Codecs oder Ausgabeendpunkte laufen
in diesem Transporttest. Hardwaredrift/-latenz, Filter-/Codecverzögerungen und
die Zuordnung zur tatsächlichen MFT-/Audioausgabe bleiben gesondert zu prüfen.
Die nachfolgenden Schritte ergänzen Ausgabezuordnung und begrenzte Planung;
physische Lippensynchronität bleibt abzunehmen.

Primärquellen: [RTP-Erfassungszeit](https://www.rfc-editor.org/rfc/rfc3550.html#section-5.1),
[SR-Zeitpaare](https://www.rfc-editor.org/rfc/rfc3550.html#section-6.4.1),
[CNAME](https://www.rfc-editor.org/rfc/rfc3550.html#section-6.5.1) sowie die gebundenen
Quellen `rtc-interceptor-0.21.1/src/{registry.rs,chain.rs,report/sender_stream.rs}`.

## Zeitbezug des tatsächlich dekodierten Kamerabilds

`Frame` kann jetzt `FrameTiming` tragen: ursprünglicher RTP-Zeitstempel,
eigener Empfangs-Instant der Access-Unit und optionale RTCP-Senderzeit. Die
Windows-Softwaredekodierung ordnet diese Angaben über `GetSampleTime` am
tatsächlichen MFT-Ausgabesample zu. Eine Ausgabe kann zu einer älteren Eingabe
gehören; die Zeit der aktuellen AU wird ihr nicht ersatzweise angehängt.
Die weiterhin monotonen 100-ns-Verarbeitungstoken sind keine Erfassungs- oder
Ausgabeuhr. Sie dienen ausschließlich als eindeutiger Schlüssel innerhalb
einer Dekoderinstanz.

Höchstens 16 angenommene Eingaben je Dekoder behalten kleine Zeitdatensätze,
keine zusätzlichen H.264-/RGB-Kopien. Erst ein erfolgreiches `ProcessInput`
legt den Datensatz an. Bei `MF_E_NOTACCEPTING` werden zuvor anstehende Ausgaben
mit ihren bisherigen Datensätzen abgeholt; die neue Eingabe benutzt beim Retry
denselben noch freien Token. Auch wegen der Anzeigegrenze übersprungene Bilder
verbrauchen ihren Datensatz. Ausgabe entfernt genau den passenden Datensatz;
fehlende, doppelte oder unbekannte Ausgabetoken und Tabellenüberlauf führen
zum sichtbaren, quellengebundenen Dekoderfehler. Eine fehlende RTCP-Senderzeit
ist hingegen zulässig und wird nicht erfunden.

Mehr als 250 ms seit Empfang der zugehörigen AU alte Bilder werden vor
RGB-Konvertierung verworfen. Eine weitere Prüfung unmittelbar vor Veröffentlichung
verhindert, dass eine lange Konvertierung oder neue Eingabe die alte Empfangszeit
auffrischt. Zukünftige Empfangs-Instant-Werte werden ebenfalls abgelehnt.
Pause, Quellen-/Revisions-/Epochenwechsel, Fehler und tatsächlicher Dekoderabbau
behalten ihre bisherigen Zäune. Neue Dekoder beginnen mit einer leeren Tabelle.
Die Zeit bleibt Teil des unveränderlichen RGB-Bilds; eine weiterhin angezeigte
letzte Aufnahme ist deshalb keine aktuelle Playhead-Messung.

Deterministische Prüfungen und ein Microsoft-Encoder-/Dekoder-Rundlauf mit
acht unterschiedlichen Helligkeitsmarkern prüfen Zuordnung, Alter und Grenzen.
Die Raumfixture verlangt jetzt nach Anfang, echtem Linkersatz und Raumwiederöffnung
auch ein veröffentlichtes Bild mit Senderzeit. Beim gemeinsamen A/V-Lauf muss
dieses Bild zur Sendergruppe der angenommenen Audiopakete gehören. Der folgende
Schritt führt den Audiozeitbezug durch Dekodierung und ASRC bis zur erfolgreichen
Softwareübergabe fort. Windows-Playhead und gemeinsame Ausgabeplanung bleiben
offen. Physische Synchronität bleibt abzunehmen.

Primärquellen: Microsoft zu [MFT-Zeitstempeln](https://learn.microsoft.com/en-us/windows/win32/medfound/time-stamps-and-durations),
[GetSampleTime](https://learn.microsoft.com/en-us/windows/win32/api/mfobjects/nf-mfobjects-imfsample-getsampletime)
und [H.264-Dekodierung](https://learn.microsoft.com/en-us/windows/win32/medfound/h-264-video-decoder).

## Zeitbezug des geschriebenen Audioquants

Die begrenzten PCM-Empfangsintervalle behalten nach der tatsächlichen
Opus-Dekodierung ihren nominalen 48-kHz-RTP-Ursprung und die optionale
RTCP-Senderzeit. Teilverbrauch, Überlauf und RTP-Wrap verschieben diese Angaben
mit den tatsächlich behaltenen Samples. Die ASRC meldet erste und letzte
fraktionale Quellposition des ausgegebenen Quants. Dabei berücksichtigt sie
das nominale Signalzentrum des kausalen Filters, also 24 Samples Verzögerung;
der interne Lesecursor allein wäre um diese Position verschoben.

Höchstens 82 bestehende Intervalle je Quelle reichen auch für die Zeitdaten.
Für den gesamten Filterträger muss die RTP-Folge zusammenpassen. Senderzeit
wird nur erhalten, wenn alle beteiligten Intervalle derselben vergleichbaren
Senderuhr folgen und innerhalb 25 µs zum nominalen Abstand passen. Fehlende oder
abweichende Senderzeit bleibt unbekannt; die Audiowerte werden deshalb weder
angehalten noch geändert. Priming, Unterlauf und Stille ohne Quellbeitrag erzeugen keine
erfundene Quellposition. Dekodier-, Reserve-, Filter-, Misch- und Regelparameter
bleiben gleich; zusätzliche Medienkopien gibt es für diese Metadaten nicht.

Erst nach erfolgreichem `output.write` veröffentlicht der Ausgabebesitzer
höchstens drei `Written`-Belege mit Quelle, Stream, Samplezahl, Positionsbereich,
ursprünglicher Empfangszeit und lokalem Abschluss-Instant. Der Kern prüft
erneut Raumrevision, aktiven Stream, Ausgabebereitschaft, höchstens 200 ms
Eingangsalter und Positions-/Senderzeitabstand. Erfolgreiche Ausgabe ohne
Quellbeitrag leert den vorherigen Beleg. Mute, Fehler, Quellenersatz/-abbau und
Raumende löschen die betroffenen Belege; alte Rückmeldungen beleben sie nicht
wieder. Diese Rückmeldung weckt die UI nicht pro Ausgabequant. Bei späterer
Verwendung muss auch ihr eigenes Alter geprüft werden.

Der Abschluss-Instant ist eine Softwarequittung, keine DAC-/Lautsprecherzeit.
Der folgende Schritt bindet den Windows-Clientpuffer an. Tatsächliche
Geräteposition, weitere Codec-/Geräteverzögerung und Drift sowie gemeinsame
Bildplanung bleiben gesondert anzubinden beziehungsweise abzunehmen.
Die nominale 48-kHz-Fortschreibung ist keine physische Uhrenkalibrierung. Auch
vergleichbare Zeiten eines geschriebenen Quants und eines dekodierten Bilds
belegen keine gemessene Lippensynchronität.

## Quellzeit am Lesekopf des Windows-Clientpuffers

Die bestehende `GetCurrentPadding`-Abfrage liefert neben freier Kapazität jetzt
einen zeitlich eingegrenzten Snapshot: kumulierte erfolgreich eingereichte
Clientframes, noch gepufferte Frames und lokales Abfrageintervall. Der Zähler
enthält die anfängliche Ausgabestille und steigt erst nach erfolgreichem
`ReleaseBuffer`. Es gibt keine zusätzliche Windows-Abfrage pro Ereignis.
`submitted - queued` bezeichnet den nächsten ungelesenen Frame des Clientpuffers.
Das ist noch keine gemessene Geräte-/DAC-Position.

Der Ausgabebesitzer behält höchstens 128 Quanta mit jeweils höchstens drei
Quellzeitbereichen. Er speichert nur Metadaten erfolgreich geschriebener PCM;
die Mediendaten werden nicht erneut kopiert. Beim nächsten gemessenen Lesekopf
wird der passende ältere Bereich gewählt. Die fraktionale Quelle wird anhand
seines eigenen ASRC-Verhältnisses und bereits berücksichtigten Filterzentrums
bestimmt. Der jüngste Schreibbeleg darf diesen älteren Bereich nicht ersetzen.
Gelesene Bereiche werden entfernt. Bei ausgeschöpftem Metadatenbudget werden
die ältesten Bereiche unbekannt, ohne ihnen neue Quellenzeiten anzuhängen.

Priming, Stille ohne Quellbeitrag, leerer Puffer und Bereiche ohne erhaltene
Metadaten liefern keine Quellzeit. Es gibt keine Fortschreibung durch einen
Unterlauf. Fehlende, über 100 ms alte oder über 10 ms lang abgefragte Snapshots,
unmögliche Füllstände, unerkannte Schreibzähleränderungen oder rückläufige
Leseköpfe verwerfen die Zuordnung. Ein neuer gültiger Zähler kann anschließend
neu ansetzen. Fehler der eigentlichen Windows-Audioabfrage bleiben wie zuvor
sichtbare Ausgabefehler; reine Zeitzuordnung verändert weder PCM noch Reserve,
Kernel, Mischverhältnis oder Schreibgröße.

Der Kern hält höchstens drei zugehörige `OutputPoint`-Werte mit RTP-/Senderzeit
und ursprünglichem Empfangs-Instant. Er prüft Ausgabebereitschaft, Raumrevision,
aktuellen Stream, Messalter, Abfrageintervall und höchstens 400 ms Eingangsalter
erneut. Das größere Eingangsalter berücksichtigt bereits geschriebenes PCM im
bis zu 200 ms großen Clientpuffer. Mute und Raumende löschen den Snapshot;
Quellenersatz, Fehler und Quellenabbau entfernen betroffene Punkte. Keine
Benachrichtigung der UI pro Snapshot. Jede spätere Verwendung muss auch das
Alter des Snapshots prüfen.

Windows-Aufrufe und Zähleraktualisierung bleiben auf dem besitzenden COM-Thread.
Der Pfad wird kompiliert und über COM-Testobjekte geprüft. Die Raumfixture
verwendet stattdessen eine ausdrücklich synthetische Schlange von sechs Quanta
einschließlich Startstille. Sie verlangt eine ältere Quellzeit am Lesekopf als
am zuletzt geschriebenen Quant sowie vergleichbare Sendergruppen zu dekodiertem
Video. Das belegt die durchgängige Zuordnung, keine reale Pufferlatenz oder
physische Lippensynchronität. Der folgende Schritt ergänzt Geräte-/QPC-Position
mit einer an Ausgabekontinuität gebundenen Zuordnung. Physische Kalibrierung und
gemeinsame Videoausgabeplanung bleiben offen.

Primärquellen: Microsoft zu [GetCurrentPadding](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nf-audioclient-iaudioclient-getcurrentpadding),
[IAudioClock::GetPosition](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nf-audioclient-iaudioclock-getposition)
und [GetFrequency](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nf-audioclient-iaudioclock-getfrequency).

## Geräteposition und zugehörige Quellzeit

Der Windows-Ausgabebesitzer kann optional `IAudioClock` beziehen. Er liest die
Gerätefrequenz einmal pro Ausgabeinstanz und danach höchstens eine Position je
vorhandenem Kapazitätsereignis. Nur `S_OK` liefert eine Messung; `S_FALSE` und
Fehler werden nicht still zu einer verlässlichen Messung. Keine Wiederholschleife.
Die von `GetPosition` gelieferte QPC-Zeit ist bereits in 100-ns-Einheiten und
wird vom Abschluss der lokalen Abfrage zurückgerechnet. Ein älterer QPC-Stempel
wird nicht auf die Rückgabezeit aufgefrischt. Das lokale Abfrageintervall bleibt
als Unsicherheit erhalten; es zertifiziert keine Genauigkeit der Hardwareuhr.

`ticks / frequency` ergibt den streamrelativen Zeitabstand, dessen nominale
48-kHz-Position mit Integerarithmetik und fraktionalem Rest berechnet wird.
Bytezähler und andere Gerätefrequenzen sind deshalb keine 48-kHz-Samplezähler.
Die Historie behält bis zu 200 ms Metadaten hinter dem Client-Lesekopf, weiterhin
höchstens 128 Quanta. Ein noch vom Gerät ausgegebenes älteres Quantum bleibt
zuordenbar, obwohl der Audioengine-Client es bereits gelesen hat. Jeder Bereich
verwendet sein eigenes ASRC-Verhältnis und das schon enthaltene Filterzentrum;
keine erneute Subtraktion derselben Filterverzögerung. Zwischen dem letzten
Sample eines Quants und einer ungeprüften Folge gibt es keine Extrapolation.

Die direkte Zuordnung zum Streamursprung gilt ausschließlich bei erhaltener
Ausgabekontinuität. Leerer Clientpuffer, verpasste Auffüllfrist, unbekannter
Schreibzähler, Rücksprung, Frequenzwechsel, unplausibler Geräte-/QPC-Fortschritt
oder zu große Beobachtungslücke sperren die Gerätezuordnung bis zu einer neuen
Ausgabeinstanz. Die Auffüllfrist benutzt den tatsächlichen Abschluss des
Schreibaufrufs vor einer eventuell verzögerten Statusveröffentlichung. Der
Füllstand muss für die Zeit seit dem frühesten Messzeitpunkt ausgereicht haben;
die nominale Verbrauchsrechnung enthält 0,2 % Reserve. Eine fehlende optionale
Uhrenmessung unterbricht Audio nicht und erfindet keinen Fortschritt. Eine kurze
Messlücke kann bei weiterhin überprüfbarer Kontinuität überstanden werden.

Geräteposition muss monoton sein und höchstens 200 ms hinter dem Clientkopf
liegen. QPC/Position werden mit konstanten Einheiten, höchstens 200 ms Abstand
und einem Plausibilitätsband von 20 ms plus 2.000 ppm geprüft. Das ist kein
Drift-Fit und keine Genauigkeitszusage. Messalter höchstens 100 ms,
Abfrageintervall höchstens 10 ms. Der Kern prüft aktuelle Quellen-/Stream-/
Raumbindung erneut; Gerätepunkte behalten ihr ursprüngliches Eingangsalter bis
höchstens 600 ms. Fehler, Quellenabbau, Mute und Raumende entfernen sie wie die
Clientpunkte. Keine UI-Benachrichtigung pro Messung und keine Medienkopien.

COM-Testobjekte prüfen den Windows-Vertrag einschließlich `S_FALSE`, Besitzerthread,
einmaliger Frequenzabfrage und älterem QPC-Stempel. Die Raumfixture ergänzt eine
ausdrücklich synthetische 44,1-kHz-Geräteuhr, 480 Clientframes hinter dem
Clientkopf. Sie prüft Zeitzuordnung und Sendergruppen, keine echte Hardware.
Die folgende Ausgabeplanung verwendet diese optionalen Punkte. Physische
Abnahme von DAC-/Bildschirmzeit, Codec-/Geräteverzögerung und Drift bleibt offen.

Primärquellen: [IAudioClock::GetPosition](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nf-audioclient-iaudioclock-getposition),
[GetFrequency](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nf-audioclient-iaudioclock-getfrequency)
und [QueryPerformanceCounter](https://learn.microsoft.com/en-us/windows/win32/api/profileapi/nf-profileapi-queryperformancecounter).

## Begrenzte Videoausgabe nach Audio-Gerätezeit

Der Videoarbeiter verwendet jetzt das `Audio` desselben Raumbesitzers. Für jedes
tatsächlich dekodierte Bild vergleicht der Kern dessen Senderzeit mit dem
zugehörigen Quellpunkt am zuletzt gemessenen Audiogerätekopf. Teilnehmer,
aktueller Audiostream, tatsächlicher Link und SDES-CNAME müssen passen.
Aktuelle Audiofreigabe und Bereitschaft, erhaltene Ausgabekontinuität, höchstens
100 ms alte Messung, höchstens 10 ms Abfrageintervall und ursprüngliches
Audioeingangsalter bis 600 ms werden erneut geprüft. RTP-Zähler verschiedener
Medien werden nicht direkt verglichen; die Senderzeit folgt den
[RTCP-Zeitpaaren](https://www.rfc-editor.org/rfc/rfc3550.html#section-5.1).

Ein Bild mehr als nominal 10 ms vor dem gemessenen Audioquellpunkt wartet.
Sobald der Abstand kleiner ist, wird es veröffentlicht. Verspätete Bilder werden
sofort gezeigt. Der letzte Gerätepunkt wird weder anhand seines Alters auf die
Gegenwart extrapoliert noch um geschätzte Codec-/Geräteverzögerungen verschoben.
Die 10-ms-Grenze ist ein Planungsparameter, keine Genauigkeitszusage.
Fehlende, alte, unterbrochene oder nicht vergleichbare Zeitzuordnung führt
unmittelbar zur unabhängigen Vorschau. Mute und Ausgabefehler halten Video
deshalb nicht an. Nach 200 ms Wartezeit fällt ein noch frühes Bild ebenfalls
auf unabhängige Veröffentlichung zurück; der Diagnosebeleg markiert diese
Wartegrenze ausdrücklich ohne behaupteten Audioabstand.

Je Quelle gibt es genau einen wartenden RGB-Platz, höchstens drei mal
320 × 180 × 3 Bytes = 518.400 zusätzliche Medienbytes neben den schon
veröffentlichten Bildern. Ein wartendes Bild wird nicht von immer neueren
Bildern verdrängt. Die Referenzdekodierung läuft weiter, während zusätzliche
RGB-Konvertierung unterbleibt; die bestehende Begrenzung auf zehn
Konvertierungen je Sekunde und Quelle gilt weiter. Keine RGB-Kopie durch die
Planung. Quellen-/Stream-/Epochenwechsel, Pause, Fehler und Raumende verwerfen
wartende Bilder. Vor Aufnahme in den Platz und unter der Publikationssperre
werden Größe und ursprüngliches Eingangsalter von höchstens 250 ms erneut
geprüft; Warten frischt dieses Alter nicht auf.

Nur mit wartendem Bild verwendet der vorhandene Besitzer eine Condvar-Wartezeit
von 10 ms zum erneuten Prüfen; sonst bleibt seine bisherige Warteweise bestehen.
Kein zusätzlicher Thread, asynchroner Task, Reporttimer oder UI-Ereignis pro
Uhrmessung. Das Betriebssystem kann die nächste Prüfung verzögern; die
[Condvar-Frist](https://doc.rust-lang.org/std/sync/struct.Condvar.html#method.wait_timeout)
ist keine harte Echtzeitgarantie. Ein danach zu altes Bild wird verworfen.
`Frame.presentation` enthält den Softwareentscheid mit tatsächlicher Haltezeit,
optionalem nominalem Audioabstand und Wartegrenzenflag. Das ist weder ein
Bildschirm-Scanoutbeleg noch eine gemessene Lippensynchronität.

Deterministische Prüfungen und frische Raumläufe sind im Abschnitt
„Begrenzte Videoausgabe nach Audio-Gerätezeit“ in [Verifikation](verification.md)
festgehalten. Physische Ausgabe-/Driftkalibrierung und Plattformabnahme bleiben
offen; Capture, Originale, Sendercodec und Audiowerte werden nicht verändert.

## Freigegebener Audioausgang mit eigenem Opus-Profil

„Erstes Mikrofon live senden“ verlangt vor dem Raumöffnen eine ausdrücklich
gewählte Mikrofonquelle. Die tatsächliche Quellenfreigabe bindet `Scope.audio`
synchron vor SDP an Recorder und Mesh; kein Defaultgerät und keine dauerhafte
Live-Einwilligung. Entfernen des letzten Mikrofons oder Sperren aller Quellen
setzt die Anforderung zurück. Stale UI kann den eingefrorenen Besitzer nicht
umgehen. Pause/Fortsetzen wirkt getrennt von der Kamera unmittelbar auf diesen
Besitzer, auch bei offline/busy; Shutdown pausiert beide tatsächlichen Hubs.
Die erste Ausbaustufe sendet nur während einer Aufnahme, ohne Quellenwechsel.

`audio_source::Timeline` und `LiveTimeline` prüfen das Format und die Zeit der
F32-Werte vor der Übergabe an Original- und Livezweige. `live_audio.rs` mischt die
Kanäle des ersten Mikrofons arithmetisch auf Mono, begrenzt Livewerte auf ±1 und
filtert/konvertiert auf 48 kHz. Andere Mikrofone bleiben getrennte Originale;
es gibt keinen stillen Wechsel zur zweiten Quelle. Die WAV-Werte, Kanalzahl,
Abtastrate und Sampleclock bleiben unverändert. Livefehler erreichen keinen
Originalwriter; ein Originalfehler beendet weiterhin den betroffenen Capturepfad.

Der Live-Audiothread verarbeitet bis zu acht
Mono-Eingangsblöcke mit je höchstens 4096 F32-Werten (128 KiB Nutzlast). Capture
übergibt mit `try_send` an einen begrenzten Tokio-Kanal. Der Capture-Callback
wartet auf keine Livekapazität. Bei vollem Kanal wird der ankommende Block verworfen und eine
Queue-Epoche erhöht. Der Empfänger entfernt damit den alten wartenden Präfix;
nachfolgender frischer Input startet den Livefilter nach der sichtbaren Lücke
neu. Ein schon verarbeiteter Block wird dadurch nicht rückwirkend abgebrochen.
Vor dem Encoder werden außerdem Blöcke entfernt, die seit der eigenen Übergabe
mehr als 200 ms warten. Das misst weder Hardware- noch Netzlatenz. Pause sperrt
alte Capture-Revisionen. Beim Schließen des Livezweigs wird der wartende
Empfänger mit einer Kanalnachricht; eine volle Queue ist bereits ein Wakeup.
Der Empfänger und seine Restwerte werden vor dem tatsächlichen Join freigegeben.
Aktueller Producer-/Consumerblock, FIR-Historie, Container/Allokation und Bibliothekspuffer
kommen hinzu. Das normalisierte Blackman-Sinc-Filter begrenzt die Grenzfrequenz
auf das kleinere von 20 kHz und 45 % der Eingangsrate. Es hat 64 Teilphasen plus
Endpunkt; für 8–192 kHz höchstens 65×193 Koeffizienten (50.180 Bytes F32).
Das begrenzt diesen Adapter, keine globale
Speicher-/Echtzeit-/Thermikgarantie. Anfang ohne vollständige Filterhistorie und
ein letzter Rest unter 20 ms werden im Livepfad verworfen, ohne Nullen zu ergänzen.

Ein libopus-Encoder pro aktivem Live-Mikrofon kodiert Mono mit 48 kHz,
20-ms-Paketen (960 Samples), 48 kbit/s Zielbitrate, begrenztem VBR und
Komplexität 5. DTX und Inband-FEC sind aus. Die Zielbitrate ist keine harte
Paketgrößen- oder Netzbitratengrenze; ein Paket darf höchstens 1200 Bytes belegen.
Der Raumhub teilt höchstens zehn kodierte Pakete (12.000 Nutzbytes) zwischen bis
zu drei Peercursorn. Langsame Peers springen nach einem verlorenen Präfix zum
aktuellen Paket; weitere bereits entnommene Peerpakete kommen hinzu. RTP-Zeit
folgt den Capture-Samplepositionen mit 48-kHz-Takt und zufälliger Basis pro Link.
SDP führt Opus gemäß RFC 7587 mit zwei Kanälen, auch für den tatsächlich als Mono
kodierten Inhalt; `stereo=0;sprop-stereo=0` benennt die Mono-Präferenz.
Paketversand folgt festen 20-ms-Zeitpunkten, statt nach jedem Schreibabschluss
neu zu beginnen. Schreibkosten und grobe Timerauflösung addieren sich so nicht
zum Takt. Mehr als 80 ms Rückstand setzt den Sendezeitplan zurück; es wird kein
langer Rückstau in einer schnellen Schleife abgespielt. Ein blockierter
Schreibversuch wird nach 80 ms verworfen. Lücken bleiben Zeitsprünge; weder aufgefüllte Samples noch Dateiarbeit
im Livepfad. Bereits unterwegs befindliche Pakete können nach Pause noch ankommen.

Capture-Revision und Quellen-/Transportgeneration sperren alte Blöcke, Fehler,
Publikationen und Besitzer nach Pause, Ersatz und Raumwechsel. Ein neuer
Filter-/Encoderlauf beginnt nach einer Samplelücke und verwirft die Restpakete.
Ein laufendes und weiterhin ausgewähltes Live-Mikrofon bleibt beim Vorbereiten,
Starten und Stoppen eines Takes geöffnet. Der Originalwriter erhält validierte
PCM-Samples ab dem vereinbarten Start. Ein kurzer PCM-Puffer im Originalzweig
ermöglicht den Schnitt am bestätigten Stoppsample. Der Livezweig verarbeitet
die eingehenden Blöcke direkt. Im laufenden Take schaltet eine Live-Pause den
Encoder ab, während die Originalaufnahme den Eingang weiter nutzt.

`native-live-audio-room-smoke.mjs` prüft tatsächliche WebRTC-/Vue-Pfade mit
synthetischem 660-Hz- und 6-kHz-Mikrofon, unabhängiger WebCodecs-Opus-Dekodierung, Signalphase gegen
RTP-Differenzen und Browser-Dekoderstatistik. Eigene Insertable-Streams-Hooks
reichen Pakete unverändert an den Browserdekoder weiter und werden mitgejoint.
Der Test hält die Freigabe des zweiten Teilnehmers zwei Sekunden zurück und
prüft die fortlaufenden RTP-Zeitstempel sowie eine Geräteöffnung während des
Takes. Er vergleicht Samples, Format und beide Grenzen des Original-WAVs mit
der Take-Zeit. Im gemischten Raum prüft er auch die MP4-Inhalte.

Der Raumhub hält feste lokale Diagnosezähler für Capture-Übergabe, Opus-
Publikation, verlorene Peercursor-Präfixe und RTP-Schreibversuche. Keine
Medienbytes, Geräte-/Peer-IDs oder wachsende Ereignislisten; keine Übertragung
zum Koordinator und keine UI-/Snapshot-Updates pro Paket. Eine Abfrage liefert
je Zähler Ereigniszahl, Einheitensumme, letzte Sampleposition und größte
Einzelmenge. Capture-Queued/Consumed/Gaps zählen Eingangsframes, übrige Capture-
Zähler Blöcke; ihre Positionen verwenden die ursprüngliche Eingangsrate.
Opus-/RTP-Positionen verwenden den 48-kHz-Quelltakt. Opus-Gaps zählen fehlende
Quellsamples, Subscriber-Skipped übersprungene publizierte Pakete; sonstige
Opus-/RTP-Zähler Pakete, außer LateUs/WriteUs mit Mikrosekunden. RTP-/Cursorwerte
summieren über Links. Generationenwechsel zählen separat und erscheinen nicht
als Cursorüberlauf. Liveabfragen der relaxed Atomics sind keine atomaren
Gesamtschnappschüsse oder CPU-/Netz-/Akustikmessungen. Die eigenständige Probe
fragt diese Werte auf Kommando ab und bewahrt bei einem Cadence-Fehler auch die
beobachteten RTP-Zeitstempel ohne Mediennutzlast. Der verbleibende `try_lock`-
Verlustpunkt der kodierten Raumhub-Publikation wird ebenfalls gezählt.

Kanalvertrag: [Tokio 1.54.1 try_send](https://docs.rs/tokio/1.54.1/tokio/sync/mpsc/struct.Sender.html#method.try_send),
[blocking_recv auf dem eigenen Thread](https://docs.rs/tokio/1.54.1/tokio/sync/mpsc/struct.Receiver.html#method.blocking_recv).

Die unabhängige Dekodierung verwendet rohe Opus-Pakete ohne Pre-skip und behält
die Codec-Anlaufzeit. Alle Pakete werden auf Dauer, Monoformat, endliche Werte
und Samplezahl geprüft. Nur die Sinus-Anpassung für den eingeschwungenen Zustand
lässt die ersten fünf Pakete jedes zusammenhängenden Laufes aus; sie zählen
weiterhin als dekodiert. Filter-/Codecverzögerung ist keine gemessene physische
Latenz. Das frühere PCMU-Profil und seine Experimente bleiben historisch im Prüfstand.

Der normale Capturepfad verwendet `opusic-c` 1.6.1 mit gebündeltem `opusic-sys`
0.7.6/libopus 1.6.1 (BSD-3-Clause). Die drei zusätzlichen Lock-Einträge sind
`opusic-c`, `opusic-sys` und `cmake` 0.1.58; alle 699 bisherigen Pakete behalten
Version, Quelle und Prüfsumme. Der C-Build benötigt CMake, Ninja und MSVC;
Härtung bleibt aktiv, DRED/OSCE sind aus. Der separate ältere Opus-Probetreiber
prüft weiterhin nur die Rückspiegelung bereits kodierter Pakete.
Echo-/Rauschverarbeitung, A/V-Synchronisierung, Live vor Aufnahme und
weitere OS-Adapter bleiben offen.
Physische Mikrofon-/Akustik-/Latenz-/Drift- und Lastabnahme sind nicht erfolgt.
Quellen: [Opus-RTP/SDP](https://www.rfc-editor.org/rfc/rfc7587.html),
[Wrapper und Buildvoraussetzungen](https://docs.rs/crate/opusic-c/1.6.1),
[libopus](https://opus-codec.org/downloads/) und die
[WebCodecs-Opus-Registrierung (Entwurf)](https://www.w3.org/TR/webcodecs-opus-codec-registration/).

Nach dem Windows-Debugbuild mit RTC/originals ist der Raumversuch ausführbar:

```powershell
node scripts/native-live-audio-room-smoke.mjs
```

Er erzeugt ausschließlich eigene Loopback-Dienste, Browserprofile und synthetische
Aufnahmen unter `work`, prüft Audio-only und gleichzeitige Kamera-/Audioausgabe
in beiden SDP-Rollen und beendet seine eigenen Prozesse. Ein vorheriger Lauf
zeigte bei bereits korrektem Inhalt regelmäßige Sprünge um elf Audiopakete,
zum Beispiel an Paket 21 und 42. Die feste Zeitplanung und die zusätzliche
Paketkadenzprüfung bearbeiten diesen Rückstau; verlorene Pakete werden nicht
als vollständig empfangene Samples gezählt.

## Freigegebener Kameraausgang mit getrenntem Liveprofil

`live.rs` gehört einem Raum und wird als `Scope.camera` mit demselben Recorder
und Mesh geteilt. Standard ist gesperrt. „Erste Kamera live senden“ in Slint
fordert die Freigabe vor dem Raumöffnen an; mindestens eine ausdrücklich
gewählte Kamera ist Voraussetzung. Die tatsächliche Quellenfreigabe friert
Layout und Live-Einwilligung zusammen ein und bindet den Raum synchron vor
der ersten SDP-Aushandlung. UI-Snapshots können diese Sperre nicht aufheben.
Die Freigabe bleibt nur bis zum Anwendungsende gespeichert; Entfernen der
letzten Kamera oder Sperren aller Quellen löscht sie. Ein neuer Raum hat einen
neuen Hub; aus einer alten Quelle kommt kein Bild in einen neuen Raum.

`media_recorder` bindet ausschließlich die erste Kamera an `live_camera.rs`.
Dieselbe NV12-Capturequelle speist Vorschau, Originalwriter und optional Live;
kein zweites Gerät wird geöffnet. Ein zusätzlicher MFT-Encoder pro Take wird
für alle Empfänger geteilt. Das Liveprofil begrenzt die Abmessungen auf 640×360
bei erhaltenem Seitenverhältnis und geraden NV12-Maßen, ohne kleine Quellen
hochzuskalieren; höchstens 15 Bilder/s und 750.000 bit/s Zielbitrate. Originale
behalten ihre Hostqualität, Bildrate und eigenen Writer. Der frühere Abzweig
aus dem Originalencoder entfällt. Ein kleineres Livebild garantiert keine
geringere Gesamtlast: Der zusätzliche Encoder und die Skalierung kosten
Rechenzeit; Energie und Thermik wurden dafür nicht gemessen.

Ein austauschbares rohes Livebild enthält höchstens 345.600 Bytes. Der Produzent
prüft Takt und Freigaberevision vor der direkten NV12-Unterabtastung; es gibt
keine zusätzliche vollaufgelöste Livekopie. Kurze `try_lock`-Abschnitte warten
nicht auf Kapazität; Skalierung erfolgt außerhalb des Locks. Neben einem gerade
skalierten Bild kann der Worker sein aktuelles Bild und ein weiteres für die
tatsächliche Dauer bis zum nächsten Quellzeitpunkt halten; MFT-interne Puffer
kommen hinzu. Lücken über eine Sekunde beginnen einen neuen
Encoderlauf statt eine falsche Bilddauer zu behaupten. Die gesamte
Anwendungsspeichernutzung ist damit nicht garantiert.

Constrained-Baseline bis Level 3.1, genau ein SPS/PPS,
Vierbyte-Längen und periodische IDRs sind Voraussetzung. Höhere/abweichende
Konfigurationen oder Bilder über 1 MiB beenden nur die Live-Ausgabe mit einem
Snapshotfehler. Originalformat/-qualität und Writerfehlerverträge bleiben erhalten.

Ein geteilter Ring hält höchstens 32 kodierte Bilder und 4 MiB Bildnutzdaten.
Pro Empfänger bleibt zusätzlich höchstens ein referenziertes Bild; keine
vollständigen Paketstapel. Ein Produzent nimmt den Ring nur mit `try_lock`.
Bei belegtem Zustand wird die Live-Kette unterbrochen und bis zum nächsten IDR
verworfen. Ein langsamer Peer überspringt seinen verlorenen Präfix ebenfalls
bis zum nächsten Schlüsselbild, ohne den Cursor anderer Peers zu ändern.
Aufnahme und Dateitransfer warten auf keine Live-Kapazität. Das ist keine
Garantie über den gesamten Prozessspeicher, Netzwerkdurchsatz oder Echtzeit.

`live_rtp.rs` schreibt einzeln höchstens 1200 Nutzbytes als Single-NAL oder FU-A,
setzt die Marke nur am Bildende und sendet SPS/PPS vor jedem IDR. Sequenz/SSRC
und zufälliger Zeitstempelanfang gehören dem jeweiligen Link; die Differenzen
stammen aus derselben monotonen Raumzeit mit 90 kHz. Ein Bild hat höchstens
250 ms Sendebudget. Fehler/Teilbilder verwerfen nur diese Live-Kette; die
Steuer-/Dateikanäle bleiben erhalten. Die feste Bibliotheksversion 0.21.1 besitzt
einen begrenzten, wartenden Anwendung→Treiberkanal; der Live-Worker leert auch
die begrenzten RTCP-Meldungen. Periodische IDRs dienen der Erholung, noch keine
PLI-gesteuerte Schlüsselbildanforderung oder adaptive Bitrate.
[H.264-RTP-Paketierung, RFC 6184](https://www.rfc-editor.org/rfc/rfc6184.html).

Quellen-ID, Änderungsrevision und atomare Aktivitätsprüfung sperren alte Bilder
nach Pause, Ersatz und Ende. Pausierte Quellen überspringen auch das Scannen
und Kopieren der AVCC-Bilder sowie die NV12-Liveskalierung. Die lokale
Pause/Fortsetzen-Schaltfläche spricht unmittelbar den tatsächlich gebundenen
Raum an, auch bei getrenntem Netzwerk oder anderweitig beschäftigter Oberfläche.
Eine vor Pause/Fortsetzen begonnene Konvertierung, Konfiguration oder Kodierung
darf nachher nicht mit der alten Revision publizieren. Fortsetzen erzeugt einen
neuen Encoderlauf mit IDR. Die Kamera-Fähigkeit bleibt über Pause und
RTC-Neuaufbau erhalten. Spätes erstmaliges
Aktivieren einer ursprünglich inaktiven SDP-Verbindung braucht noch eine
Aushandlung. Nur der Kamera-Slot wird sendonly; Audio/Bildschirm bleiben
inactive. Raum-/UI-Status wird bei Zustandsänderungen geweckt, nicht bei jedem
Bild. Der sendende Worker gehört dem Link und wird beim tatsächlichen Abbau
mit abgewartet. Kamera-/Codecfehler und ein fehlgeschlagener Live-Start je Link
sind von Originalstatus und Dateiübernahme getrennt sichtbar.

Stop/Quellenende sperrt die Veröffentlichung vor einem eventuell noch laufenden
Encoder-Join. Alle Capturequellen werden zuerst gestoppt und tatsächlich
gejoint; danach werden die Originaldateien abgeschlossen. Ein gehaltener
Live-Join verzögert diese Dateisicherung nicht. Der Recorder-/Raumbesitzer und
seine Freigabe bleiben dennoch bis zum tatsächlichen Live-Threadende erhalten,
auch nach abgebrochenem Warten oder in Drop. Shutdown pausiert den tatsächlichen
Raum synchron. Livefehler beeinflussen den Originalstatus nicht und werden
ohne automatische Wiederholschleife angezeigt; neuer Versuch beim nächsten Take.

```powershell
$env:CARGO_BUILD_JOBS = '2'
cargo build --workspace --all-features --bins --examples --offline --locked
node scripts/native-live-room-smoke.mjs
```

Die neue Probe verwendet den echten Vue-Mesh und den Rust-Raumactor, eigenen
Koordinator/Vite und isolierte Profile. Beide SDP-Rollen, Web-H.264-Dekodierung,
Liveprofil 640×360/15 fps gegenüber Originalen in 1280×720/30 fps,
Bildinhalt/-zeitstempel über einen unabhängig decodierten 16-Bit-Quellbildzähler,
Pause, tatsächlicher RTC-Neuaufbau während pausiertem
Live und weiterlaufendem Take, Fortsetzen und Stop werden getrennt von der
erneut geöffneten Originalaufnahme geprüft. Automatischer Webexport wird in
dieser Fixture zurückgestellt. Kein Sensor-, physischer Timing-, TLS-/TURN-,
Viergeräte-, Mobil-, Last- oder Thermiknachweis; Live-Audio, Bildschirm und
native Wiedergabe sind weiterhin offen. Die normale Freigabe-/Pauseoberfläche
wird gesondert im synthetischen Winit-Testfenster geprüft. Ergebnisse
und genaue Quellstände stehen in [verification.md](verification.md).

## Take-Vertrag und eigener Videoworker

Der Windows-Originalencoder verarbeitet bereits während Prepare ein erzeugtes
schwarzes NV12-Bild vollständig. Dieses Bild gelangt in keinen Dateiwriter oder
Liveausgang. Erst nach erfolgreichem Drain, Verwerfen aller Puffer und Zurücksetzen
der Zeitbasis darf der Worker Prepared melden. Transform und MF/COM bleiben
dabei auf demselben Besitzerthread erhalten. Das erste echte Eingangsbild wird
als Schlüsselbild angefordert und von der bestehenden Timeline darauf geprüft.
Ein bereits verwendeter Aufnahmestream darf nicht erneut so vorbereitet werden.
Das verschiebt verzögerte Codecinitialisierung vor den gemeinsamen Start, ohne
Originalbilder in größeren Rohbildqueues zu verstecken. Laufzeit-/Speicher-/
Dateisystemstörungen können weiterhin einen ausdrücklichen Teilbestand erzeugen.
[MFT-Puffer verwerfen](https://learn.microsoft.com/en-us/windows/win32/medfound/mft-message-command-flush),
[nächstes Schlüsselbild anfordern](https://learn.microsoft.com/en-us/windows/win32/medfound/codecapi-avencvideoforcekeyframe).

`packages/native-core/src/recorder.rs` erzeugt `PreparedTake` nur mit einer
verwendbaren aktuellen Uhrabbildung. Raum, Teilnehmer, Take, Vorbereitungsbefehl,
Teilnehmerliste, Serverepoche und monotone Uhr bleiben gebunden. Start verlangt
die Bestätigung aller ausgewählten Teilnehmer, dieselbe Vorbereitung und eine
weiterhin verwendbare Raumzeit. Mehr als 250 ms verspätete oder mehr als fünf Sekunden
vorauseilende Starts werden abgelehnt, ebenso mehr als 15 Sekunden alte
Vorbereitungen. Diese Grenzen ersetzen keine Messung der Geräteverzögerung.

Die Vorbereitung hält ihre unveränderliche Clock-Mapping-ID fest. Spätere
Messungen ändern diese Metadaten nicht. Start und Stop werden mit derselben
Abbildung in die lokale monotone Zeit umgerechnet. Ein offline bestätigter
Abbau kann diese Abbildung behalten; eine neue Serverepoche oder ein anderer
Raumursprung darf sie nicht umbenennen. Der Raumdispatch übernimmt einen
belegten Stop derselben Epoche oder meldet einen Epochenwechsel ausdrücklich
als Unterbrechung an den Worker.

`apps/native/src/video_worker.rs` besitzt für einen Take einen blockierenden
Encoderthread und einen untergeordneten Dateiworker in `video_worker/store.rs`.
MTA/Encoder bleiben ausschließlich auf ihrem ursprünglichen Thread; nur kodierte
AVCC-Bilder wechseln per Move zum Dateiworker. Der Worker meldet seine Vorbereitung nach Codecinitialisierung,
Schreibprüfung und dauerhaften Metadaten. Das ist noch keine bestätigte
Kameraquelle: Der Quellenadapter muss zusätzlich vorbereitet sein, bevor der
Raumactor positiv bestätigt. Der Videoworker selbst öffnet keinen Sensor.

Der Dateiworker nimmt höchstens 120 kodierte Bilder und 16 MiB Bildnutzdaten
auf. Der aktuelle Datei-/Codecausgang, Konfiguration, Paketnachweise und
Betriebssystempuffer kommen hinzu. Der Codec wartet auf keine Schreibkapazität;
voller Puffer und Speicherfehler enden ausdrücklich als Teilbestand. Ein voller
kodierter Schreibpuffer hat eine eigene Fehlermeldung. Langsame Segmentprüfung,
Hashlesung, Sync und Commit blockieren dadurch nicht unmittelbar den Codec.
Es gibt keine vergrößerte NV12-Queue und keine stillen Bildverluste.

Der Dateiworker leert bei normalem Schließen und Pufferüberlauf den bereits
angenommenen Präfix in Reihenfolge. Bei einem tatsächlichen Schreibfehler werden
nicht schreibbare Restpakete verworfen und der Fehler weitergereicht. Erst nach
Codec-Drain und tatsächlichem Dateiworker-Join endet die CaptureLease und darf
der gemeinsame Aufnahmeabschluss folgen. Scoped-Thread und expliziter Drop-Join
halten diese Reihenfolge auch beim Unwind und beim Abbruch eines äußeren Await.
Gesicherte Fortschrittswerte wecken den Raum bei erstem Bild, Segmentabschluss
und Ende; kein UI-Update für jedes kodierte Bild.

Die Eingangsqueue enthält höchstens 16 NV12-Bilder und höchstens 16 MiB
Bilddaten; der gerade verarbeitete Eingang und interne MFT-Puffer kommen hinzu.
Das unveränderte Bytebudget lässt kleinen Bildern mehr als die frühere
100-ms-Reserve von drei Bildern bei 30 fps. Große Bilder erreichen weiterhin
zuerst die Bytegrenze; kein 4K- oder allgemeiner Echtzeitnachweis. Ein voller
Puffer bleibt ein ausdrücklicher Fehler, ohne Kapazitätswarten der Quelle.
Start und Stop besitzen eigene begrenzte Plätze. Stop folgt allen zuvor
angenommenen Bildern und sperrt weitere Eingänge sofort. Überlauf und ungültige
Eingänge sind ausdrückliche Teilbestandsfehler. Der Worker wartet ohne
Leerlauf-Polltimer auf einer Condition Variable. Ein einzelner künstlicher oder
dateibasierter Pull-Erzeuger kann zusätzlich auf `Notify`-Kapazität warten;
das ist keine Reservierung für mehrere Produzenten. Echtzeitcallbacks bleiben
nicht blockierend. Stop, Schließen und Thread-Unwind wecken wartende Erzeuger.
Neue MP4-Segmente beginnen an
IDRs nach mindestens zwei Sekunden; die vorhandenen Viersekunden-/Größenbudgets
bleiben maßgeblich. Ausbleibende IDRs erzeugen einen Fehler, keine unbegrenzte
Datei. Bildzeiten werden nicht auf den FPS-Hinweis gerundet.

Stop führt Drain, Segmentprüfung/-Commit und die vorhandene Abschlussprüfung
aus. Schließen ohne Stop erhält den gesicherten Präfix als Teilbestand.
Eine `CaptureLease` hält die Aufnahme auch vor dem ersten Bild und zwischen
Segmenten gegen einen vorzeitigen fremden Abschluss gesperrt. Sie endet erst
nach Drain und letztem Segmentcommit, bevor der eigene Abschluss beginnt.
Gesicherte Dauern werden aus bestätigten Segmenten summiert; erst die bestehende
Abschlussprüfung liest den Gesamtbestand erneut, ohne vorgeschaltete zweite
vollständige Hashlesung.
`close()` wartet auf den Encoderthread samt tatsächlichem Dateiworker-Join; nach abgebrochenem Await bleibt
derselbe Join erhalten. Auch `Drop` wartet vor Freigabe des Ablageeigentümers.
Ein nicht zurückkehrender OS-/Dateiaufruf kann deshalb den Abschluss aufhalten;
ein Timeout meldet keine erfundene Freigabe. Der Raumactor bindet diesen
Lebenszyklus optional an; reale Quellen und der normale Fensterfluss bleiben
bis zu deren tatsächlicher Integration ungeprüft.

Separater synthetischer Windows-Treiber und unabhängige MP4-Prüfung:

```powershell
pwsh -File scripts/native-build.ps1
node scripts/native-video-worker-smoke.mjs
```

Der Treiber verwendet beschleunigte künstliche Bildzeiten und ausdrücklich
synthetische Uhrantworten mit demselben lokalen Ursprung. Er ersetzt weder die
separat geprüfte WSS-Raumzeitmessung noch einen Sensor-/Latenz-/Echtzeitnachweis.
Originale bleiben ausschließlich in neuen Testablagen unter `work/`.

## Windows-NV12/H.264-Encoderadapter

`apps/native/src/video_encoder.rs` und `video_encoder/windows.rs` stellen einen
wiederverwendbaren synchronen Codecadapter bereit. Original- und Liveworker des
normalen Clients verwenden ihn getrennt. Der separate `video_encode_probe`
prüft zusätzlich sein Format, seine Zeitbasis und Fehlerpfade unabhängig.
Ohne ausdrücklich gewählte und vorbereitete Quellen bleibt Medienbereitschaft
falsch. Es gibt keinen synthetischen Aufnahmeknopf im Produkt.

Der Adapter erzeugt `CMSH264EncoderMFT` direkt und setzt zuerst H.264-Ausgabe,
dann progressiven, dicht gepackten NV12-Eingang. Baseline und ausdrücklich null
B-Frames passen zum vorhandenen MP4-Schreiber ohne Bildumordnung. Angefordert
werden zwei Encoderworker, niedrige Latenz und ein GOP-Abstand von ungefähr einer
Sekunde gemäß Bildratenhinweis. Das begrenzt keine anderen Windows-Threads.
Bitrate und Bildratenhinweis stammen aus den Einstellungen; tatsächliche
Bildzeiten kommen jeweils vom Aufrufer. Die aktuelle Zulassung reicht bis
3840 × 2160 und 60 Bilder/s, getestet wurde 320 × 180; daraus folgt keine Zusage,
dass jede zugelassene Einstellung vom installierten Codec unterstützt wird.
Kein DXGI-Gerätemanager oder Hardwareencoder wird gewählt. Diese erste Anbindung
entscheidet noch keine endgültigen Live-/Originalqualitätsprofile.
[Microsoft: H.264-Encoder und Eigenschaften](https://learn.microsoft.com/en-us/windows/win32/medfound/h-264-video-encoder).

Der MTA-Eigentümer initialisiert COM und Media Foundation und gibt alle
Transforms, Media Types, Samples und Puffer vor `MFShutdown`/`CoUninitialize`
frei. Der Encodertyp kann nicht zwischen Threads verschoben werden. Gepinnte
Media-Foundation-Puffer werden auch bei Fehlern entsperrt; zurückgegebene
Sample-/Eventreferenzen werden ausgeglichen freigegeben. Ein Codecaufruf ist
synchron und kann blockieren; der Medienworker wartet sein tatsächliches
Ende ab. Kein eigener Hintergrundthread wird vom Adapter abgetrennt.
[Microsoft: synchrones MFT-Modell](https://learn.microsoft.com/en-us/windows/win32/medfound/basic-mft-processing-model),
[Ausgabesamples und Events](https://learn.microsoft.com/en-us/windows/win32/api/mftransform/ns-mftransform-mft_output_data_buffer).

Höchstens 16 angenommene, noch nicht ausgegebene Bilder; höchstens 16 MiB je
kodiertem Paket, 64 KiB Konfiguration und 256 NAL-Einheiten je Paket. NV12-Größe
und Pufferanforderungen werden vor der Übernahme geprüft. Diese Grenzen sind
keine Prozess-RSS-Zusage für Windows-interne Allokationen. `NEED_MORE_INPUT`
beendet die Ausgabeabfrage; begrenzter Fortschritt und ein einzelner Retry bei
Backpressure verhindern eine unbeschränkte Pollschleife. Pakete gehen direkt an
den Aufrufer, ohne den ganzen Clip im Adapter zu sammeln.

SPS/PPS aus `MF_MT_MPEG_SEQUENCE_HEADER` und Bildpakete kommen in Annex B. Der
Adapter erzeugt die vorhandene AVC-Konfiguration mit einem SPS/PPS und
Vierbyte-NAL-Längen. Passende Inband-SPS/PPS werden entfernt; geänderte oder
unbekannte Konfigurationen werden abgewiesen. IDR wird aus den tatsächlichen
NAL-Typen bestimmt. Erste Ausgabe ohne IDR, fehlende/umgeordnete Ausgabe,
abweichende PTS/DTS oder Bilddauer werden nicht als gültiger Bestand behandelt.
Eine begrenzte Zeitliste vergleicht jedes ausgegebene Bild mit seiner
angenommenen Eingabe in 100-ns-Einheiten. Variable Mikrosekundenzeiten werden
nicht auf den Bildratenhinweis gerundet. Erfolgreicher Drain verlangt eine leere
Liste. Jeder Eingabe-, Codec- oder Übernahmefehler sperrt weitere Eingaben und
einen nachträglichen erfolgreichen Abschluss.
[Microsoft: Sequenzheader](https://learn.microsoft.com/en-us/windows/win32/medfound/mf-mt-mpeg-sequence-header-attribute),
[H.264-Bildpakete](https://learn.microsoft.com/en-us/windows/win32/medfound/video-subtype-guids).

Reproduktion unter Windows mit Rust 1.99.1/MSVC, maximal zwei Cargo-Jobs:

```powershell
pwsh -File scripts/native-build.ps1 -Action Test
pwsh -File scripts/native-build.ps1
node scripts/native-video-encode-smoke.mjs
```

Der Treiber erzeugt ausschließlich wechselnde graue NV12-Bilder auf einem
gejointen Worker, verwendet den echten MFT und `Archive::avc` und prüft
Segmentbeleg/Dateihash. Ein eigener Loopback-HTTP-Server und ein isoliertes
Headless-Edge-Profil liefern MP4 und Mediabunny an den tatsächlichen Webdecoder.
Drei unabhängige Encoderläufe prüfen je 60 Bilder, variable Bilddauern, Luma,
Größe und vollständigen Drain. Ein Übernahmefehler nach zwölf Bildern sowie
ungültige NV12-Daten prüfen die Fehlersperre und fehlende Segmentbestätigung.
Der Bestand wird ohne Capture-/Uhr-/Abschlussbeleg ausdrücklich nicht als ganze
fertige Aufnahme gemeldet. Keine Kamera, kein Mikrofon, RTC-Transfer oder echter
System-Ordnerdialog ist an diesem Nachweis beteiligt. Ergebnisse und Grenzen
stehen in [verification.md](verification.md).

## Transport- und Medienauswahl, 03.11.2026

Für den ersten gemischten Transportversuch sind WebRTC.rs und der zugehörige
rtc-Protokollkern exakt auf **0.21.1** fixiert, hinter dem optionalen Cargo-Feature
`rtc` in packages/native-core. Tokio und Ring sind ausdrücklich gewählt. Der
Stack stellt ICE einschließlich STUN/TURN, DTLS/SRTP, RTP/RTCP und SCTP bereit;
Capture, Codecs, Wiedergabe und Originalablage sind getrennte Aufgaben. Die
Steuerungsanwendung aktiviert dieses Feature. Die offiziellen
0.21-Unterlagen beschreiben einen neuen Async-Treiber über dem Sans-I/O-Kern,
begrenzbare DataChannel-Sendepuffer und das explizite Abwarten des Treiberendes
beim Schließen. Auf diese Eigenschaften stützt sich der erste kleine Adapter;
kein API-Stabilitätsversprechen vor 1.0.
[Projekt und Architektur](https://github.com/webrtc-rs/webrtc),
[fixierte Paketmetadaten](https://crates.io/api/v1/crates/webrtc/0.21.1),
[Treiber und Builder](https://github.com/webrtc-rs/webrtc/blob/v0.21.1/src/peer_connection/mod.rs).

Als Alternative wurde str0m 0.24.1 betrachtet: Sans-I/O ohne eigene Threads und
mit Frame-/RTP-Schnittstelle, ebenfalls MIT oder Apache-2.0. Laut Projekt fehlt
ein eingebauter TURN-Client; auch Capture, Encoder, Decoder und Audioausgabe
gehören nicht dazu. Für LocalTakes bereits vorhandene Relay-Anforderung wäre
zusätzliche TURN-Anbindung nötig. Daher zuerst WebRTC.rs erproben. Ein erfolgreicher
Windows-Versuch belegt keine Android-/Apple-Unterstützung oder TURN-Verbindung.
[str0m-Funktionsvergleich](https://github.com/algesten/str0m),
[Paketmetadaten](https://crates.io/api/v1/crates/str0m/0.24.1).

Die WebRTC.rs-/rtc-Pakete deklarieren MIT/Apache-2.0; ihre unveränderten
Lizenztexte müssen bei einer späteren Verteilung enthalten sein. Der bereits
aufgelöste Ring-Kryptobackend hat eigene Apache-2.0-/ISC-Hinweise. Die Wahl
dieses Transports fügt keinen kostenpflichtigen Dienst und keine Codec-Lizenz
hinzu. Eine vollständige transitive Lizenz-/Notice-Sammlung bleibt Teil der
Paketierung; Quellcode-Lizenz, Codec-Implementierung und Verteilung sind separat
zu prüfen.
[WebRTC.rs-Lizenz](https://github.com/webrtc-rs/webrtc/blob/v0.21.1/LICENSE-MIT),
[Ring-Lizenzhinweise](https://github.com/briansmith/ring/blob/main/LICENSE).

Für kurze Original-MP4-Dateien ist **mp4 0.14.0** jetzt exakt hinter dem
optionalen Kernfeature `originals` eingebunden: MIT, Reader/Writer,
H.264-Konfiguration und Samples. Der normale Slint-Client aktiviert dieses
Feature nun für den Originalempfang. Neu im damaligen Lockfile waren nur
mp4 und num-rational 0.4.2 (MIT oder Apache-2.0); vorhandene Registry-Versionen
wurden nicht aktualisiert. Chrono 0.4.45 war bereits aufgelöst und dient ohne
Standardfeatures der Prüfung der UTC-Metadaten.
Der Writer verlangt `Write + Seek` und schreibt die abschließenden Tabellen
erst in `write_end`; das allein liefert keinen Crash-Commit. Der native Kern
schließt kurze vollständige Segmente, synchronisiert und prüft sie und
veröffentlicht Datei und Segmentbeleg ohne Überschreiben. Eine dauerhafte
Empfangsbestätigung erfordert zusätzlich den unten beschriebenen Empfänger.
Android-SAF und Apple-Dateifreigaben dürfen dabei nicht als beliebig seekbare
POSIX-Dateien behandelt werden. F32-WAV braucht seinen eigenen begrenzten
Schreib-/Headerpfad wie der Webclient.
[MP4-Projekt](https://github.com/alfg/mp4-rust),
[Writer der eingebundenen Revision](https://github.com/alfg/mp4-rust/blob/18f1718b70955e2982f81b9827aa396b533c4fbc/src/writer.rs),
[Version](https://crates.io/api/v1/crates/mp4/0.14.0).

OpenH264 0.9.9 und opus 0.4.0 wurden als mögliche Softwareadapter geprüft,
aber nicht eingebunden: OpenH264 bindet C/C++-Quellen beziehungsweise eine
separat geladene Bibliothek ein; Wrapper und Kern deklarieren BSD-2. Die
opus-Bindings deklarieren MIT/Apache-2.0 und benötigen libopus. Das ersetzt
weder die jeweiligen nativen Build-/Verteilungsprüfungen noch einen Nachweis
geringer Kopier- und Encoderlast. Die bisherigen OS-Codec-Kandidaten bleiben
für die Capture-/Wiedergabeprobe offen.
[OpenH264-Wrapper](https://github.com/ralfbiedert/openh264-rs),
[Opus-Wrapper](https://github.com/SpaceManiac/opus-rs).

`packages/native-core/src/rtc.rs` ordnet drei Slots Audio/Kamera/Bildschirm zu,
übernimmt angebotene Slots beim Antworten und begrenzt Metadatenereignisse auf
32 und vorzeitige ICE-Kandidaten auf 128. Der SCTP-Sendeschwellwert ist auf
256 KiB je Kanal gesetzt; parallel zugelassene Sender können jeweils noch eine
Nachricht hinzufügen. Das ist kein harter Gesamtspeicher-Nachweis.
Ein verlorenes Metadatenereignis bricht die Probe sichtbar ab. Der Aufrufer
registriert nur tatsächlich unterstützte Codecs. Kontrolltext bleibt wie im
Web auf 15.000 UTF-16-Einheiten begrenzt, Dateimarker auf 1.024; die UTF-8-
Bytehüllen sind entsprechend höchstens 45.000 beziehungsweise 3.072 Bytes.
Binärchunks bleiben höchstens 16.384 Bytes groß.
`mesh.rs` bindet diese Links an den authentifizierten Raumautomaten. Signale
müssen zur aktuellen Teilnehmer-connectionId und linkId gehören; interne
Generationen verwerfen bereits gepufferte Callbacks alter Worker. Ausgemusterte
Link-IDs werden innerhalb derselben Socketgeneration nicht wiederverwendet.
Ein Kandidat allein ersetzt keinen Link. ICE-Server, kurzlebige TURN-Zugangsdaten
und Transportpolicy stammen aus Welcome, erscheinen aber nicht in Snapshots.
Höchstens drei Remotes, 16 Eingangsbefehle je Link, 64 gemeinsame Ereignisse,
128 vorzeitige Kandidaten und 128 ausgemusterte Links je Remote; bei Überlauf
wird die Verbindung erneuert. Aufbau/Kanäle haben 15 Sekunden Frist, ein
unterbrochener RTC-Link drei Sekunden. Fehler bauen nur den betroffenen Link
neu auf; Raumidentität und Koordinationssocket bleiben dabei bestehen.

Raumwechsel, Reconnect und Anwendungsschluss stoppen kooperativ und warten
Treiber sowie eigene Kanalworker ab. Der Slint-Worker lässt hierfür die Runtime
laufen, statt die Raumfuture fallenzulassen. Ein nach fünf Sekunden noch
ausstehender Bibliotheksabbau wird als Fehler gemeldet; weitere Aufrufe warten
auf dieselbe gehaltene Close-Task. Sie starten keinen zweiten scheinbar
erfolgreichen Close. Unbestätigter Abbau hält Identitätslease und Raumwechsel
gesperrt. Das ist ein Sicherheitsstopp, keine erfolgreiche Trennung.

WebRTC.rs 0.21.1 wartet intern höchstens 100 ms auf den Treiber und kann ihn
danach nur abbrechen. Deshalb reicht allein das erfolgreiche Bibliotheks-Close
nicht als Task-Join. `rtc_runtime.rs` delegiert unverändert an Tokio, erfasst
aber jede pro Link gestartete Bibliothekstask. Ihr Future wird einschließlich
Ressourcen vor dem Freigabesignal verworfen, auch bei Abbruch vor dem ersten
Poll. Close wartet zusätzlich auf diesen Bestand null und anschließend auf
die eigenen Kanalworker. Keine globale Runtime und kein zusätzlicher
Reaktorpool. TURN-Freigaben bleiben trotzdem Best Effort; kein Nachweis, dass
ein externer TURN-Server eine Freigabe empfangen hat.

Der normale Windows-Client aktiviert `rtc` und `originals`. Drei inaktive Medienslots
öffnen keine Quelle und versprechen keinen Decoder; die Oberfläche zeigt den
Zustand der Direktverbindung und der Übernahme. Medienbereitschaft benötigt
separat eine ausdrücklich freigegebene Kamera, Ablage und aktuelle Raumzeit.
Archivbereitschaft erfordert eine geprüfte lokale Originalablage. Empfang
erfordert zusätzlich die aktuelle Host-/Zielrolle. Ohne diese Freigabe erhalten Originalangebote ausschließlich
`cancel`; mit Freigabe stellt der Dateiworker `stored`/`complete` nach dauerhafter
Prüfung aus. Die Test-RTP-Rückspiegelung ist kein Produktadapter.

## Lokale Übernahme vollständiger Originale

`Archive::import_originals(sourceArchive, recordingId, participantId, cancel, progress)`
übernimmt einen vollständigen Teilnehmerbestand aus einer zweiten, ausdrücklich
geöffneten lokalen Ablage. Der CLI benötigt nur das Kernfeature `originals`:

```powershell
target/debug/examples/originals_import.exe SOURCE_ARCHIVE EXISTING_DESTINATION_ARCHIVE RECORDING_ID PARTICIPANT_ID
```

Beide gewöhnlichen Archivwurzeln müssen getrennt und dürfen nicht ineinander
verschachtelt sein. Die Quelle ist der vorhandene Rohbestand unter
`local/<recordingId>/<participantId>` im unterstützten gemeinsamen Web-/Nativeformat.
Ein Web-Archivkatalog mit abgeleiteten WAV-/MP4-Ausgaben allein ist keine Quelle.
Aufnahme-, Teilnehmer-, Spur-, Epochen- und Clock-IDs sowie sämtliche übernommenen
Originalbytes bleiben erhalten. Profilidentität und gespeicherte Raumzugänge
werden nicht verändert.

Slint bietet denselben Umfang als „Originale in zweites Archiv übernehmen“:

1. Den Raum trennen und unter „Originalablage und Übertragung“ das Quellarchiv öffnen.
2. Unter „Originale übernehmen und Medien exportieren“ den Teilnehmerbestand
   ausdrücklich auswählen und mit „Zielordner wählen“ ein vorhandenes zweites
   Archiv bestimmen. Aufnahme- und Teilnehmer-ID werden vollständig angezeigt;
   die Liste wählt nicht automatisch ihren ersten Eintrag.
3. Die Übernahme starten. Fortschritt und Ergebnis heißen „Originalübernahme“;
   „Vorgang abbrechen“ verlangt den kooperativen Abbruch und wartet dessen Ende ab.

Die bestehende Ordnerwahl und der gemeinsame Dateiarbeiter werden wiederverwendet.
Quellarchiv und Profil bleiben bis zum tatsächlichen Threadende gebunden;
der zweite Archivbesitzer bleibt im selben Arbeiter bis zur Rückkehr gehalten.
Raumöffnung, Quellwechsel und weitere Dateiaufträge bleiben währenddessen gesperrt.
Auch eine abgebrochene asynchrone Wartefuture gibt diese Besitzer nicht vorzeitig
frei. Ein nach Belegveröffentlichung angeforderter Abbruch nimmt den bestätigten
Import nicht zurück. Erst nach tatsächlichem Join erscheint das Ergebnis mit
vollen IDs, neu kopierten/erneut geprüften Dateien, Medien-/Metadatenzahlen,
Quellfingerprint, Manifest- und Beleg-SHA256 sowie Zielpfad. Fehler und Quellwechsel
entfernen vorherige Erfolgsdetails. Lange Auswahltexte und IDs vergrößern die
Auswahllisten und den Ergebnisbereich nicht über die verfügbare Fensterbreite.

Der erste Umfang verlangt einen vollständigen Scan mit bestätigter Abdeckung,
bestätigten Segmenten und gültigen bekannten Zusatzmetadaten innerhalb des
bestehenden Inline-Prüfbudgets. Teilbestände, unbestätigte Medienreste, beschädigte
Dateien und nicht unterstützte Zusatzdaten werden vor Beginn der Zielübernahme
abgewiesen und in der Quelle erhalten. Diese Beschränkung ist keine Änderung an
der bisherigen Wiederherstellung oder am Export vorhandener Teilbestände.

Der vorhandene native Scan und Metadatenplan liefern die vollständige bekannte
Dateiliste; keine Pfade aus fremden Katalogen. Höchstens 300.000 Deskriptoren,
1 TiB Dateisumme und 8 MiB deterministisch kodierter Importplan, zusätzlich die
bisherigen Scan-/Segment-/Metadatenbudgets. Vor Kopien werden alle Quellhashes und
vorhandenen Zieldateien geprüft. Ein Zielkonflikt bleibt erhalten. Kopien verwenden
64-KiB-Puffer, eigene temporäre Dateien im Zielordner, Flush, Rücklesen und
Veröffentlichung ohne Ersetzen. Der Aufnahmeabschluss kommt nach den übrigen
Originaldateien.

Beide Archivbesitzer und exklusive Teilnehmerbindungen bleiben bis zur tatsächlichen
Rückkehr gehalten. Danach werden Quelle und Ziel einschließlich Metadatenplan und
Rohdateihashes zweimal erneut abgeglichen. Erst der letzte bestätigte Dateischritt
veröffentlicht den unveränderlichen Importbeleg unter
`local/<recordingId>/<participantId>/metadata/imports/<Manifest-SHA256>.json`.
Er bindet Identität, Quellfingerprint, Deskriptormanifest, Datei-/Bytezahlen und den
beobachteten vollständigen Zielbestand. Wiederholung prüft vorhandene Originale
erneut und erhält deren Bytes/Änderungszeiten sowie denselben Beleg. Abbruch vor
dem Commit lässt bestätigte Präfixe für einen Folgeversuch stehen; eine späte
Abbruchanforderung nach dem Commit nimmt einen bestätigten Beleg nicht zurück.

Der Beleg ist eine vergangene lokale Importbeobachtung, keine Netzwerkquittung,
Sitzungsmitgliedschaft oder Originalfreigabe. Die Quelle wird nicht bereinigt;
`networkDeliveryVerified` und `retirementAllowed` bleiben false. Der Import selbst
dekodiert keine Medien. Kooperative Dateibindungen und wiederholte Lesepässe schützen
nicht vor allen fremden Dateisystemrennen. Blockierende OS-I/O hat keine harte
Abbruchfrist; ein harter Prozess-/Stromabbruch vor dem letzten Beleg ist kein
bestätigter Import. Tatsächliche Builds und Laufzeitbelege stehen im Prüfstand.

### Ausdrückliche Übernahme bestätigter Teilbestände

Der getrennte Kern-/CLI-Weg `Archive::import_partial_originals` übernimmt einen
bestätigten Ausschnitt eines unvollständigen Teilnehmerbestands. Er verlangt
mindestens ein gültig belegtes Mediensegment, lesbare gültige Spurköpfe und
unterstützte gültige bekannte Metadaten innerhalb der bisherigen Budgets.
Vollständige Quellen werden auf diesem Weg abgewiesen; `import_originals` bleibt
unverändert streng. Slint bietet denselben Teilumfang ausdrücklich getrennt als
„Bestätigten Teilbestand übernehmen“. Quelle ist die geöffnete Originalablage;
Aufnahme-/Teilnehmer-ID und vorhandenen zweiten Zielordner ausdrücklich wählen.
Es gibt keine automatische Erstauswahl oder Umstellung des Vollimports.

Die Teilaktion verwendet denselben besessenen Dateiarbeiter, Fortschritt und
Abbruch wie Vollimport und Export. Quellarchiv, Zielarchiv und Profil bleiben bis
zum tatsächlichen Threadende gebunden, auch bei verworfenem Await oder Job.
Erst danach zeigt „Teilübernahme“ das Ergebnis mit vollständigen IDs, Datei-/
Medien-/Metadatenzahlen, beiden Fingerprints und Manifest-/Beleghashes.
Quelle und Ziel bleiben sichtbar Teilbestände; kein Abschluss wurde übernommen.
Quellhinweise/-reste/-warnungen und Zielhinweise/-reste/-warnungen stehen getrennt
im Ergebnis. Fehler und Quellwechsel entfernen vorherige Erfolgsdetails.
Raumöffnung, Quellwechsel und weitere Dateiaufträge bleiben bis zum wirklichen
Ende gesperrt. Ein vorhandener Vollbestand benötigt die ausdrücklich gewählte
Vollimportaktion; Teilübernahme in ein bereits abgeschlossenes Ziel bleibt ein Fehler.

```powershell
cargo build -p localtake-native-core --features originals --example partial_originals_import
target/debug/examples/partial_originals_import.exe SOURCE_ARCHIVE EXISTING_DESTINATION_ARCHIVE RECORDING_ID PARTICIPANT_ID
```

Der Teilimport verwendet dieselbe Pfadprüfung, 64-KiB-Kopie, Flush/Rücklesen und
Veröffentlichung ohne Ersetzen. Beide Archiv- und Teilnehmerbesitzer bleiben bis
zur tatsächlichen Rückkehr gebunden. Bekannte Zieldateien mit abweichenden Bytes
werden vor weiteren Kopien abgewiesen. Ein vorhandener Zielabschluss verhindert
den Teilimport ebenfalls. Nach den Kopien müssen Quellfingerprint und vollständige
kopierte Deskriptorliste unverändert passen; Ziel und Quelle werden erneut gelesen.
Quell- und Zielhinweise dürfen sich unterscheiden, da unbestätigte Reste in der
Quelle bleiben. Das Ziel muss genau die geplante bekannte Dateimenge enthalten.

Ein Aufnahmeabschluss wird niemals kopiert oder erfunden. Auch bei vollständig
übernommenen vorhandenen Segmenten bleibt das Ziel deshalb ausdrücklich ein
Teilbestand. Beschädigte/unbestätigte Medien und deren nicht bestätigte Belege,
interne Journale sowie unbekannte Dateien bleiben in der Quelle. Ihre Kopie oder
Validität wird nicht behauptet. Ungültige bekannte Zusatzmetadaten führen im ersten
Umfang vor den Kopien zur Abweisung. Der Quellbestand wird nicht bereinigt.

Erst der abschließende Abgleich veröffentlicht
`local/<recordingId>/<participantId>/metadata/partial-imports/<Manifest-SHA256>.json`.
Version 1, Scope `participant-originals-partial`, bindet volle IDs, Quell-/Zielfingerprint,
die geplante Deskriptorliste über die Domain `localtake-partial-original-import-v1`,
Datei-/Byte-/Segmentzahlen und getrennte beobachtete Hinweise/Reste für beide Seiten.
`sourceComplete`, `destinationComplete`, `completionCopied`, `uncommittedCopied`,
`networkDeliveryVerified` und `retirementAllowed` sind false; die Hashbestätigung
gilt ausschließlich für die geplanten übernommenen Rohdateien. Quell-/Zielfingerprints
sind native Inventarbindungen und kein Hash sämtlicher unbekannter Restbytes.

Wiederholung erhält Bytes, Änderungszeiten und denselben Beleg. Weitere später
bestätigte Quellsegmente können einen neuen unveränderlichen Teilbeleg erhalten.
Abbruch erhält gesicherte Präfixe; ein später Abbruch nimmt den veröffentlichten
Beleg nicht zurück. Wird dieselbe Quelle später wirklich vollständig, kann der
strenge Vollimport passende Rohdateien erneut prüfen und den echten Abschluss
ergänzen. Frühere Teilbelege bleiben historische Beobachtungen; keine Umwertung
zu Vollständigkeits-/Netzwerk-/Löschfreigaben.

## Originalablage, Abschluss und Transfer

Der optionale Kernbaustein `originals` schreibt jetzt kurze lokale Originalsegmente
im vorhandenen Weblayout: `original_format.rs`, `original_media.rs` und
`originals.rs`. Er ist an Raumautomat und Slint, noch nicht an einen Recorder gebunden.
F32-WAV erhält Rate, Kanäle und Samplepositionen ohne Resampling. MP4 erhält
bereits kodierte AVC-Pakete; Movie-/Track-Zeitbasis ist eine Mikrosekunde.
Gemessene variable Dauern bleiben erhalten. Der Adaptervertrag verlangt vier
Bytes NAL-Längen, eine SPS/PPS, einen IDR-Start und keine B-Frame-Umsortierung.
Das ist kein nativer Encoder/Decoder oder allgemeiner HDR-Nachweis.

Ein neu geschriebenes natives Segment darf höchstens vier Sekunden, eine MP4-Paketfolge 64 MiB und ein
einzelnes Paket 16 MiB umfassen; insgesamt gelten 256 MiB Dateigrenze und 960
Videobilder. WAV wird in kleinen Blöcken geschrieben, MP4 direkt auf eine seekbare
Datei. Der MP4-Muxer kann intern einen Chunk puffern. Kleine Paketbelege halten
Timing und SHA-256, keine zweite vollständige Paketfolge. Harte Echtzeit-,
Speicher- oder Handy-Lastwerte wurden damit noch nicht gemessen.

Vor einer Bestätigung stehen Header-/Containerabschluss, Abgleich mit dem
eingehenden PCM-/Paket-Hash, Synchronisation und Rücklesen. Medienname und
Segmentbeleg werden ohne Überschreiben veröffentlicht und erneut geprüft.
Archiv- und Epochenschreibsperren verhindern konkurrierende kooperierende native Autoren; andere
Quellen dürfen parallel schreiben. Alle Namespace-Komponenten werden auf
gewöhnliche Dateien/Verzeichnisse geprüft; Windows-Reparse-Pfade werden
abgelehnt. Diese Dateisperren sind keine gemeinsame Sperrdomäne mit Web Locks
des Browsers. Das ist kein handlebasierter Schutz gegen einen gleichzeitig
manipulierenden fremden Prozess desselben Kontos.

Vor dem ersten Medienblock wird ein Journal mit Take-/Teilnehmer-/Spur-/Epoch-/
Clock-ID, Sequenz, Start und temporärem Dateinamen gespeichert. Erst nach
Eingangsprüfung und Dateischluss entsteht eine getrennte Sequenzreservierung
mit Größe, Hash und endgültigen Segmentmetadaten. `catalog` entdeckt vorhandene
Identitäten; `scan` zählt ausschließlich gültige Belege. Explizites `recover`
kann eine solche fertig geprüfte temporäre Datei oder eine veröffentlichte Datei
ohne Beleg reparieren, ohne neue Quelldaten. Wiederholung ist idempotent.
Unfertige Dateien ohne Abschlusskandidat und beschädigte Originale bleiben
erhalten und erhalten keine Bestätigung. Es gibt keine zeitbasierte Löschung.
Inventar und JSON-Größen sind begrenzt; Fehler bleiben sichtbar.

Das gilt für gewöhnliche lokale Dateisysteme. Gleichermaßen atomare
Veröffentlichung auf SAF-/Cloud-/Apple-Dateianbietern und Stromausfallsicherheit
sind nicht nachgewiesen. Der endgültige Medienname verwendet Veröffentlichung
ohne Ersetzen; die Wiederherstellung einer temporären Datei braucht einen
Hardlink im selben Verzeichnis. Ein Anbieter ohne diese Operation liefert einen
sichtbaren Fehler und braucht einen eigenen Adapter.

`original_finalization.rs` prüft jetzt den vorhandenen `completion.json`-Vertrag:
erwartete Quellen, Art, Status, Segmentanzahl, Bytezahlen und gespeicherte Dauer.
Die gemeinsame Aufnahme-Schreibsperre ist für Quellen geteilt, für Abschluss und
Empfänger exklusiv. `finish` kann aktive Quellen nicht überholen. Nach dem
Abschluss dürfen keine neuen Medienschreiber in denselben Take starten.
Marker werden ohne Ersetzen veröffentlicht und erneut aus dem Dateisystem
geprüft. Fehlende oder widersprüchliche Abschlüsse bleiben partiell.

Der lokale Aufnahmezeitraum wird aus der Vereinigung der Segmentintervalle
je Quelle geprüft, einschließlich Epochenwechsel. Überlappende Epochen dürfen
fehlende Zeit nicht durch doppelt gezählte Dauer verstecken. Toleranz wie bei der
Webreferenz: mindestens 250 ms beziehungsweise zwei Bilder. Unterschiedliche
Clock-Epochen innerhalb eines Abschlusses verhindern eine Vollständigkeitsmeldung.
Alle Clock-/Ereignisdateien und Spurköpfe gehen in die Prüfung ein. Quellenwarnungen
bleiben getrennt von Fehlern. Ohne Timing wird kein vollständiger nativer Bestand
bescheinigt; alte Dateien bleiben auswertbar und partiell übertragbar. Das ist
noch keine Zeitkorrektur, Drift-/Kamera-/Mikrofonkalibrierung oder Timelineausgabe.

`original_transfer.rs` empfängt den bestehenden Web-Dateivertrag: Angebot,
Inventarseiten mit höchstens acht Einträgen, `get`, `begin`/16-KiB-Blöcke/`end`,
`stored` und `complete`. Der Aufrufer muss die tatsächlich authentifizierten
aktuellen Raum-/Absender-/Ziel-IDs und seine Hostbefugnis liefern. Angebotsraum
und Eigentümer müssen dazu passen; Pfade, UUIDs, Seitengrößen, Datei-/Gesamtgröße,
Eindeutigkeit, Hashes und Markerreihenfolge sind begrenzt und geprüft. Ein Fehler
beendet den Transfer. Das logische Manifestbudget beträgt 64 MiB bei höchstens
300.000 Dateien; dies ist keine gemessene Obergrenze des Prozess-RSS.
Die nativen Schreibgrenzen von vier Sekunden und 960 Bildern gelten nicht mehr
als Lesebeschränkung. Dateinamen mit zehn (erster nativer Schreiber) oder zwölf
(Webschreiber) Mikrosekundenstellen müssen genau zu Sequenz und Start passen.
Datei-/Inventarbudgets und die übrigen Metadatenschemata bleiben begrenzt;
allgemeiner Legacy-Import ist weiterhin nicht nachgewiesen. Unquittierte Quellen
bleiben beim Sender erhalten.

Dateien werden blockweise geschrieben, synchronisiert, zurückgelesen und ohne
Überschreiben veröffentlicht. Erst danach darf `stored` zurückkehren. Ein
Wiederholungsangebot verifiziert vorhandene Dateien neu und quittiert sie ohne
erneuten Datentransfer. Erst nach frischer Prüfung aller angebotenen Dateien,
Aufnahmeprüfung und unveränderlichem Inventarbeleg unter `metadata/received`
folgt `complete`. Ein vollständiges Angebot darf keinen nur partiell belegten
Take abschließen. Der Abschluss einer Byteübernahme bestätigt für sich keine
vollständige Aufnahme. Unfertige `.part`-Dateien samt zugehörigen Journalen und
Konflikte bleiben erhalten. Der native Empfänger löscht keine Originale.

`original_sender.rs` liest ausschließlich eigene verifizierte Aufnahmebestände
des aktuellen Raums; Prüftakes sind ausgeschlossen. Eine exklusive Aufnahmesperre
bleibt vom frischen Manifest bis zum Abschluss bestehen. Dateien werden vor
der Übertragung sowie nach dem Lesen erneut gehasht; veränderte Bytes erhalten
keinen Endmarker. Das Wire-Format bleibt beim vorhandenen Webvertrag und
höchstens 16 KiB je Datenblock. Passende, geordnete `stored` müssen alle Dateien
bestätigen, bevor `complete` wirksam wird. Alte Transfer-IDs werden ignoriert.
Nach frischer Gesamtprüfung schreibt und liest der Sender einen unveränderlichen
Ziel-/Manifestbeleg unter `metadata/transfers` zurück. Alle Verzeichniskomponenten
müssen gewöhnliche lokale Verzeichnisse sein, auch beim Lesen alter Belege.
Ein identischer Zielbestand wird danach nicht erneut angeboten; andere Ziele,
spätere Abschlüsse oder geänderte Bestände brauchen einen eigenen Beleg. Fehlt
das letzte ACK, kann ein neues Angebot alle gültigen Zieldateien wiederverwenden.
Native Originale bleiben unabhängig vom vollständigen oder partiellen Abschluss
erhalten; automatische Quellenbereinigung ist hier nicht implementiert.

`original_worker.rs` hält genau einen eigenen blockierenden I/O-Thread pro
instanziiertem Empfänger oder Sender und höchstens acht wartende Eingaben. Es gibt keinen
neuen Thread pro Block. Hashprüfungen lesen in kleinen Blöcken. Ein abgebrochener
wartender Aufruf bekommt kein spätes ACK; ein Close-Zeitlimit behält dieselbe
Join-Task bis zum tatsächlichen Threadende. Der Dateieigentümer hält seine Sperren
bis dahin. Ein voller Eingang beendet die Übernahme sichtbar. Der Raumautomat
schließt und joint den Worker jetzt vor Freigabe seiner Identitätslease;
ausgemusterte Socket-/Linkgenerationen und widerrufene Ablagefreigaben werden
vor jedem weiteren Dateiaufruf/ACK abgefangen.
Bloßes Verwerfen eines Threadhandles wartet nicht dessen Ende ab;
blockierende Tokio-Arbeit lässt sich nach dem Start nicht per Abort stoppen.
[Rust-Threadhandle](https://doc.rust-lang.org/std/thread/struct.JoinHandle.html),
[Tokio 1.54.1: blockierende Arbeit](https://docs.rs/tokio/1.54.1/tokio/task/fn.spawn_blocking.html),
[Rust-Dateisperren](https://doc.rust-lang.org/std/fs/struct.File.html#method.try_lock_shared).

`archive_session.rs` bindet die Ablage an die aktuelle Raumidentität. Freigabe
verlangt den verbundenen Host und dessen explizite Empfangsziel-ID; der Quellpeer
muss mit aktueller connectionId verbunden sein und darf weder aufnehmen noch
finalisieren. Vorbereitung, Aufnahme und gemeinsames Stoppen sperren die Übernahme.
Angebote für andere Räume/Eigentümer sowie Prüftakes werden abgelehnt. Ein
gespeicherter Ordner macht einen nativen Gast nicht zum Empfangsziel.
`archiveReady` beschreibt jetzt für beide Rollen die verfügbare lokale Ablage,
nicht die Hostbefugnis; Medienbereitschaft verlangt separat eine freigegebene Quelle. Gastversand
verlangt den tatsächlichen verbundenen Host mit passender Ziel-ID, aktueller
connectionId und Archivbereitschaft sowie inaktive Aufnahmezustände. Der Gast
nimmt weiterhin keine fremden Originalangebote an. `archive_send_session.rs`
führt pro Freigabe einen Durchlauf aus; unveränderte Raumbroadcasts starten
keine periodischen Vollprüfungen. Die ausdrückliche erneute Prüfung startet
eine neue Freigabegeneration und wartet die vorige Dateiarbeit ab.

Jeder Link hat höchstens acht gepufferte Wire-Eingaben und einen bei Bedarf gestarteten
I/O-Thread, insgesamt höchstens drei. Dateiblöcke bleiben 16 KiB; die vorhandenen
SCTP-Puffer kommen hinzu. Ein separater Freigabegenerator verhindert, dass
ausstehende Aufrufe oder gepufferte Nachrichten nach Widerruf wieder wirksam
werden. Unveränderte Raumbroadcasts widerrufen keine laufende Arbeit. Ein Wechsel
der Quell-connectionId widerruft vor dem Warten auf den alten Eigentümer.
30 Sekunden ohne Antwort beenden das Warten auf Netzwerkpartner. Eigene
Datei-/Hasharbeit hat diese Netzwerkfrist nicht; ein 31-Sekunden-Regressionstest
prüft das, ohne daraus einen Mehr-GiB-Nachweis abzuleiten. Bei Abbruch wird das
tatsächliche Ende der zugrunde liegenden I/O trotzdem abgewartet. Raumwechsel, Trennung und
Fensterschluss warten auf Dateiarbeit und RTC-Treiber. Bei Dateizugriffsfehlern
wird die Archivbereitschaft ausgeschaltet; vorhandene Dateien bleiben erhalten.

Unter „Originalablage und Übertragung“ öffnet „Ordner wählen …“ unter Windows
den angebundenen Systemdialog. Nach bestätigter Auswahl geht der Pfad an die
bestehende Ablageprüfung; das angezeigte Pfadfeld ist dort schreibgeschützt.
Andere Plattformen behalten bis zum jeweiligen Adapter das manuelle Pfadfeld
und „Prüfen und verwenden“. Ändern und Deaktivieren sind bei getrenntem Raum
möglich. Der I/O-Check schreibt/synchronisiert/
liest ausschließlich eine eigene temporäre Prüfdatei. Die Wahl wird atomar im
nativen Profil gespeichert. Neustart prüft und öffnet denselben vorhandenen
Ordner erneut; fehlende Datenträger werden nicht durch neu angelegte Ordner
ersetzt. Gesperrte/unlesbare Ablagen bleiben deaktiviert mit sichtbarem Fehler.
Ein verbundener Gast kann mit „Übertragung erneut prüfen“ eine erneute Prüfung
eigener ausstehender Bestände anstoßen. Statusmeldungen zeigen Versand und
Zielbelegprüfung; eigene Originale bleiben erhalten.
Die Oberfläche zeigt einen Metadatenkatalog erhaltener Bestände; das ist keine
erneute Vollprüfung oder Exportansicht. Systempicker der übrigen Plattformen,
SAF-/Apple-Anbieterrechte und Suspendadapter
sind noch offen. Ein Host ohne Medienadapter
kann vorhandene Gastbestände übernehmen, bleibt aber für eine neue gemeinsame
Aufnahme unbereit.

### Windows-Geräteübersicht

„Geräte anzeigen“ fragt auf ausdrücklichen Klick aktive Audioeingänge und
Audioausgänge über MMDevice sowie Kamerametadaten über Media Foundation ab.
Die Oberfläche zeigt Namen, Windows-Standardgerät und das gespeicherte
Audioformat. Es gibt keine automatische Abfrage beim Start und keinen
periodischen Gerätescan. Der Knopf aktualisiert die Liste nach Geräteänderungen;
Kameraauswahl ist vor dem Raumöffnen möglich. Hotplug-Benachrichtigungen,
Audioauswahl ist über explizite Slint-Freigaben eingebunden; laufender Quellenwechsel
ist noch offen.

Audio liest ausschließlich den Property Store, einschließlich
`PKEY_AudioEngine_DeviceFormat`. Das ist das gewählte Geräteformat im gemeinsamen
Windows-Modus; es ist weder die Liste aller unterstützten Formate noch zwingend
das interne Verarbeitungsformat von `IAudioClient::GetMixFormat`. Die Anzeige
belegt keine aufnahmefähige Quelle, Zugriffsrechte oder tatsächlichen Samples.
PCM-/Float-WAVEFORMATEX und WAVEFORMATEXTENSIBLE werden aus begrenzten Bytes
gelesen; widersprüchliche Längen, Kanal-/Bit-/Blockraten und unbekannte Subformate
bleiben als unbestätigtes Format sichtbar.
[Microsoft: Geräteformat-Eigenschaft](https://learn.microsoft.com/en-us/windows/win32/coreaudio/pkey-audioengine-deviceformat),
[Geräte- und Verarbeitungsformate](https://learn.microsoft.com/en-us/windows/win32/coreaudio/device-formats),
[WAVEFORMATEXTENSIBLE](https://learn.microsoft.com/en-us/windows/win32/api/mmreg/ns-mmreg-waveformatextensible).

Kameras werden nur über `MFEnumDeviceSources` und die Attribute ihrer
`IMFActivate`-Einträge aufgelistet. Es erfolgt kein `ActivateObject`, kein
SourceReader und kein Lesen von Kamerabildern; Kameraformate bleiben ausdrücklich
ungeprüft. Auch Audio verwendet kein `IMMDevice::Activate`, `IAudioClient` oder
Aufnahmestream. Der Code aktiviert damit keine Aufnahmequelle und fordert keine
Aufnahmefreigabe an. Eine spätere Medienintegration muss Rechte und tatsächlich
geöffnete Formate gesondert prüfen.
[Microsoft: Kameraliste und Aktivierung](https://learn.microsoft.com/en-us/windows/win32/medfound/enumerating-video-capture-devices).

Ein eigener MTA-Thread besitzt die gesamte Abfrage, COM-Objekte und
Media-Foundation-Lebensdauer. Strings, PROPVARIANTs und Aktivierungsarray werden
auch bei Teilfehlern freigegeben. Ein Gerät mit fehlenden Formateigenschaften
bleibt gelistet; Gruppenfehler verstecken die anderen Gerätegruppen nicht.
Höchstens 128 Einträge je Gruppe, 4096 UTF-16-Einheiten je Kennung und 4096 Bytes
je Audioformat werden übernommen. Das begrenzt die eigene Bestandskopie; die
interne Speicherbelegung der Windows-Enumeration wird damit nicht begrenzt.
Kennungen bleiben ausschließlich im Arbeitsspeicher, außerhalb des Raum-Snapshots,
der Profilablage und der Diagnosen. Die Oberfläche zeigt höchstens 256 Zeichen
je Namen und keine Rohkennungen.

Nur eine Abfrage und ein Ergebnis sind gleichzeitig möglich. Ein 50-ms-UI-Timer
läuft ausschließlich während dieser Abfrage und stoppt nach deren tatsächlichem
Threadende. Anwendungsschluss sperrt neue Anfragen und verspätete Ergebnisse,
fordert kooperativen Stopp an und joint den tatsächlichen Thread vor dem
Freigeben des Profils. Ein gerade blockierender Windows-Aufruf lässt sich nicht
vorzeitig abbrechen; das Schließen wartet auf dessen Rückkehr. Andere Plattformen
zeigen die noch fehlende Geräteabfrage ausdrücklich an. Medienbereitschaft und
Prepare-Antwort bleiben unverändert gesperrt.

Reine Metadatenprobe unter Windows, ohne Profil-/Dateizugriff oder Aufnahme:

```powershell
pwsh -File scripts/native-build.ps1 -Action Test
pwsh -File scripts/native-build.ps1
target/debug/examples/device_probe.exe
```

Die Probe meldet nur Anzahlen, Standardkennzeichen, Formate und bereinigte
Fehlercodes, keine Gerätenamen oder Kennungen. Die tatsächlichen Prüfergebnisse
stehen in [verification.md](verification.md).

### Windows-Ordneradapter

`apps/native/src/folder_picker.rs` verwendet den Common Item Dialog als
`IFileOpenDialog` mit `FOS_PICKFOLDERS`, `FOS_FORCEFILESYSTEM` und Prüfung auf
bestehende Pfade. Der Aufruf bleibt im COM-STA des UI-Threads mit tatsächlichem
Slint-Owner-HWND; COM-Schnittstellen werden nicht an den Sitzungsworker übertragen.
`Show` führt die Windows-Modalschleife aus. Die Hintergrundthreads für Raum und
Dateiarbeit bleiben getrennt. Es entsteht kein neuer Thread pro Auswahl.
Der persistente Slint-WindowHandle bleibt bis zur Rückkehr gehalten. Native
Zeichenketten werden nach der Übernahme mit `CoTaskMemFree` freigegeben;
erfolgreiche COM-Initialisierung wird auch bei Fehlern ausgeglichen.
[Microsoft: Common Item Dialog](https://learn.microsoft.com/en-us/windows/win32/shell/common-file-dialog),
[Show und Abbruch](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-imodalwindow-show),
[Freigabe von GetDisplayName](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ishellitem-getdisplayname).

Ein fehlender gespeicherter Startpfad wird nicht angelegt oder aktiviert. Abbruch
liefert keinen Ablagebefehl; native Fehler zeigen einen Code, ohne die bisherige
Wahl umzuschreiben. Der Anwendungsschluss fordert den offenen Dialog im selben
Apartment zum Abbruch auf und sperrt eine spätere Pfadübernahme. Verbundener Raum,
laufende Arbeit, bereits geöffnete Auswahl und Schlusszustand sperren den Callback.
Die erfolgreiche Auswahl allein bestätigt noch keinen Dateizugriff: Erst die
bestehende Hintergrundprüfung und atomare Profilwahl aktivieren die Ablage.
Die tatsächliche Windows-Dialogbedienung ist inzwischen mit einem isolierten
Profil geprüft: Start im gespeicherten Testordner, Abbruch per Escape ohne
Änderung der gespeicherten Auswahl, Bestätigung eines Ordners mit Umlaut,
griechischem Zeichen und Emoji, sichtbare erfolgreiche Ablageprüfung sowie
geordneter Schluss und Neustart mit derselben erneut geprüften Auswahl. Beide
Kontrolldateien bleiben erhalten, beide eigenen Clientprozesse beenden mit Code 0.
Die Bedienung erfolgte über Computer Use im normalen Debugclient, ohne Kamera,
Mikrofon oder Raumverbindung. Der Anwendungsschluss bei noch offenem Dialog
wurde nicht separat ausgelöst; der native `Close`-Pfad bleibt dafür ungeprüft.
[Microsoft: Close aus einem Callback](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifiledialog-close).

Unter Windows werden `windows = 0.62.2` (MIT/Apache-2.0) und
`raw-window-handle = 0.6.2` (MIT/Apache-2.0/Zlib) nun direkt verwendet; beide
Versionen standen bereits im Lockfile. Slint aktiviert `raw-window-handle-06`.
Das Lockfile ergänzt ausschließlich diese Abhängigkeitskanten; keine neue
Registry-Version. Die übrigen OS-Datei-/Berechtigungsadapter bleiben offen.

Reproduktion unter Windows, Rust 1.99.1/MSVC, maximal zwei Cargo-Jobs:

```powershell
$env:CARGO_BUILD_JOBS = '2'
cargo test --locked -p localtake-native-core --features 'rtc,originals' -p localtake-server
cargo build --locked -p localtake-native-core --features originals --example archive_probe
cargo build --locked -p localtake-native-core --features 'rtc,originals' --example room_probe
node scripts/native-originals-smoke.mjs
node scripts/native-transfer-smoke.mjs
node scripts/native-control-smoke.mjs
```

Die Probe nutzt tatsächliche Rust-Datei-/Muxerfunktionen, Canvas-H.264 und
berechnete F32-Samples, eigene Koordinator-/Vite-Prozesse und ein isoliertes
Edge-Profil. Der wirkliche Web-`LocalStore` liest eine Kopie des nativen Layouts
in isolierter OPFS; die Web-Medienbibliothek dekodiert MP4/WAV. Das ist keine
native Ordnerfreigabe. Keine Kamera-/Mikrofonrechte oder Nutzeroriginale werden
verwendet. Prozessabbrüche betreffen nur die jeweils eigene Probe.

Die Transferprobe verwendet den tatsächlichen Web-TransferManager,
AutomaticSync und LocalStore sowie den echten Rust-Empfangsworker. Ein
Testadapter leitet die unveränderten Kanaltexte/Dateiblöcke über NDJSON weiter.
Dieser Lauf beweist keine RTC-Verbindung oder Raum-/Hostzulassung. Getrennt
geprüfte RTC-Proben werden nicht als neue Transferintegration ausgegeben.
Erfolgreicher Abschluss, verlorenes Final-ACK, Medienveröffentlichung und
Teilbestände werden mit hartem Prozessneustart und Webreload geprüft. Native
Originale bleiben beim Empfänger erhalten; AutomaticSync des Webgasts speichert
seinen Beleg und bereinigt ausschließlich vollständige eigene Testoriginale.

Die Raumprobe verwendet tatsächliche Rust-Auth-/WSS-/RTC- und Vue-Raum-/Mesh-/
TransferManager-/AutomaticSync-Pfade ohne Weiterleitung von Wire-Nachrichten
über Probe-stdin. Webgast → nativer Host prüft nach Prozessstopp fünf von neun
Dateien wieder und fordert vier an. Nativer Gast → Webhost prüft sechs von neun
wieder und fordert drei an. Native synthetische WAV-Quellen entstehen vorher
mit dem vorhandenen Muxerprobetreiber, der Webhost nutzt isolierte OPFS.
Beide Richtungen prüfen Hashes und Wiederaufnahme mit unveränderter Identität.
Der native Zielbeleg verhindert nach weiterem Neustart und manueller Prüfung
ein erneutes Angebot, während seine Originale erhalten bleiben. Ein umgeleiteter
Metadaten-Elternordner wird selbst mit passendem kopiertem Beleg abgelehnt.
Das sind Loopback-/WAV-Nachweise; MP4 und kodierter RTP-Transport bleiben
separate Proben, keine physischen Kamera-/Mikrofon- oder Mehr-GiB-Tests.

`scripts/native-capture-transfer-smoke.mjs` verbindet zusätzlich die tatsächliche
Raumaufnahme mit dem Originaltransfer. Beide Teilnehmer nehmen denselben
Koordinator-Take auf: Windows-MFT/NV12 plus zwei unterschiedliche WAV-Quellen
im nativen Client, Canvas/AudioContext im Webclient. Der vorhandene Raumadapter
schließt alle Quellen/Writer, bevor der Sender den unveränderlichen Bestand
automatisch anbietet. Während Capture darf kein Angebot erscheinen. Die Probe
leitet weder Aufnahmebefehle noch Medien durch Node weiter.

Native Gastaufnahme → Webhost und Webgastaufnahme → nativer Host werden nach
einem dauerhaft bestätigten Mediensegment durch harten Stopp des jeweils
nativen Prozesses unterbrochen. Wiederöffnung benutzt denselben Profil-/
Archivordner und dieselbe Identität. Bestätigte Dateien werden geprüft und
wiederverwendet; erst der vollständige Bestand erhält das Final-ACK. Sämtliche
Manifestdateien werden byteweise über SHA-256/Größe verglichen. Native Originale
bleiben nach Zielbeleg erhalten; vollständige Web-Testoriginale werden erst nach
persistiertem Zielbeleg freigegeben. Erneute native Bestandsprüfung bietet den
bestätigten Take nicht wieder an und startet keine neue Aufnahme.

Die Probe benutzt echte lokale HTTP-/WebSocket-/Uhrantworten und RTC-Dateikanäle,
isolierte OPFS beziehungsweise gewöhnliche Testordner. Die Quellen sind rein
synthetisch, Live-Senden ist pausiert und die drei Medien-Slots bleiben inaktiv.
Automatischer Webexport wird nur in dieser Fixture zurückgestellt, damit die
empfangenen Originale separat geprüft werden können. Das ist kein Vorschau-/
Live-/Sensor-/TLS-/Mobil-/Exportnachweis. Der Probetreiber akzeptiert neben dem
bisherigen automatischen Erstellen die Startarten `manual` (neuer Testordner)
und `reopen` (vorhandener Testordner), danach `join`/`resume`/`syncArchive` per stdin.

## Web-Archivbelege in der nativen Bestandsübersicht

Die native Ablageübersicht liest vorhandene Web-Kataloge unter
`<Raum>/<Aufnahme-YYYY-MM-DD_HH-MM-SS-UUID-Präfix>/metadata/<Teilnehmer-ID>.archive.json`
beziehungsweise `.transfer.json`. `Archive::web_archives` liefert diese getrennt
von nativen Originalbeständen und Sitzungsrostern. Öffnen, gespeichertes Wiederöffnen,
Aktualisieren und Abschalten verwenden den bestehenden Archivauftrag. Slint zeigt
vollständige Aufnahme-/Teilnehmer-IDs, Namen, Pfad und den erklärten Bestand;
Dateizahlen und Vollständigkeit sind ausdrücklich Angaben „laut Beleg“.
Beschädigte erkannte Belege und begrenzte/fehlgeschlagene Verzeichnisscans bleiben
sichtbar, ohne gesunde native Originalbestände unzugänglich zu machen.

Dies ist ausschließlich Metadatenentdeckung. Referenzierte Medien-, Original- und
Metadatendateien werden nicht geöffnet. `integrityVerified` und
`fingerprintsVerified` bleiben false; der gespeicherte Web-Fingerprint wird nur
syntaktisch geprüft. Die Web-Berechnung verwendet unter anderem die genaue
JavaScript-JSON-Darstellung und wird hier nicht angenähert. Ein Übertragungsbeleg
mit Ziel-ID bestätigt keine erneut geprüfte Zustellung. Web-Belege werden nicht
zu auswählbaren Original-/Sitzungsquellen für Export oder Senden und lösen keine
Originalfreigabe aus. Native Veröffentlichung ist inzwischen als ausdrücklicher
Kern-/CLI-/Slint-Auftrag implementiert; verifizierte Übernahme allein aus diesen
abgeleiteten Webarchiven und Originalfreigabebelege bleiben offen. Der getrennte
Rohoriginalimport ist im oben beschriebenen vollständigen Umfang implementiert.

Unterstützt ist Version 1 mit passenden Dateinamen-/Teilnehmer-IDs und exakt zum
gefundenen Ordner passenden Pfadangaben; Groß-/Kleinschreibungsaliase werden nicht
normalisiert. Aufnahme-, Spur-, Segment-, Clock- und Descriptorfelder werden gegen
den unterstützten nativen Typ-/Wertebereich geprüft. Dieser ist ein begrenzter
Teilumfang des Webformats: nicht unterstützte Werte bleiben als Belegfehler sichtbar.
Hashsyntax, Segment-/Spurbezug, eindeutige Identitäten, sichere relative Descriptorpfade,
16-MiB-Chunkanzahlen und sichere Ganzzahlgrößen werden geprüft; das beweist keine
Medienabdeckung oder tatsächlichen Dateiinhalte.

Scanbudgets: 1.024 Einträge im Wurzelordner, 256 je Raum, insgesamt 1.024 erkannte
Takeordner und 1.024 Einträge je Metadatenordner. Höchstens 512 Belege einschließlich
fehlerhafter Kandidaten, 128 zusätzliche Scanprobleme, 8 MiB JSON je Beleg und 16 MiB
insgesamt. Pro Beleg höchstens 64 Spuren, 100.000 Segmente/Originaldeskriptoren,
1.024 Mediendateien, 8.192 Metadatendeskriptoren und 32.768 Chunkhashes;
Probleme/Warnungen jeweils höchstens 1.000. Grenzüberschreitungen werden sichtbar.
Das sind Dateilese-/Modellbudgets, kein Prozess-RAM-Limit oder vollständiger
Großbestandsnachweis. Umleitungen werden an jedem gefundenen Pfadabschnitt
abgewiesen; Dateigröße/Änderungszeit werden um den begrenzten Lesevorgang verglichen.
Kooperierende Archivbindung schützt nicht vor beliebigen fremden Schreibern oder
allen Dateisystemrennen. Keine neue UI-Pollschleife, Geräte- oder Netzwerkaktion.

Die Laufzeitprobe verwendet den tatsächlichen Webexport und dessen geprüften
Katalogleser, danach den nativen Leser und echte Slint-Callbacks. Ein synthetischer
Transferbeleg prüft nur das bestehende Serializerformat, keinen neuen Transfer/ACK.
Nachweise und getrennte Umleitungs-/Gerätegrenzen in [Verifikation](verification.md).

### Native Veröffentlichung eines Web-Archivbelegs

`Archive::export_web_archive(recording, participant, destination, path, cancel, progress)`
exportiert einen nativen Teilnehmerbestand in eine ausdrücklich ausgewählte,
bereits vorhandene gewöhnliche Zielwurzel. Quelle und Ziel müssen getrennte,
nicht ineinander verschachtelte Wurzeln sein. Der CLI verwendet nur `originals`:

```powershell
target/debug/examples/web_archive_export.exe SOURCE_ARCHIVE EXISTING_WEB_ROOT ROOM TAKE RECORDING_ID PARTICIPANT_ID
```

`ROOM` und `TAKE` sind zwei sichere einzelne Verzeichnisnamen. `TAKE` folgt dem
Webformat `Aufnahme-YYYY-MM-DD_HH-MM-SS-<erste zwölf Zeichen der recordingId>`.
Der Aufrufer gibt den bereits bestimmten Zeit-/Raumnamen an; der Kern berechnet
hier keine neue Zeitzonenzuordnung. Reservierte interne Räume, Windows-Gerätenamen,
relative Ausbrüche und Umleitungen werden abgewiesen.

Slint bietet denselben Teilnehmerexport als fünfte Aktion „Für den Webclient
exportieren“ an. Die vorhandene Bestandsauswahl bindet volle Aufnahme-/Teilnehmer-
IDs; ein Platzhalter startet keinen Auftrag. Zielwurzel wird ausdrücklich mit
dem vorhandenen Ordnerdialog gewählt. Beim gewählten Bestand steht der relative
Web-Ausgabepfad mit Hinweis auf die zusätzliche native Zwischenkopie.
Die UI verwendet den eigenen Namensraum `Native-Archiv` und ein UTC-Datum aus
`sessionStartedAt`, andernfalls `createdAt`, mit zwölf Zeichen der Aufnahme-ID.
`web_archive_path` ist dieselbe begrenzte Ableitung für Vorschau und Dateiarbeiter;
der Arbeiter liest die gewählten vollen IDs vor dem Start frisch aus der nativen
Metadatenliste. Ungültige Datums-/Identitätsdaten ergeben keinen Webpfad.
Das ist keine Nachbildung des Berliner Webformatierers: Bereits vorhandene
anders benannte Webordner werden im UI-Weg nicht automatisch gesucht oder
zusammengeführt. Der CLI behält seinen ausdrücklich vorgegebenen Pfad.

Der bestehende gemeinsame Dateibesitzer verarbeitet auch diesen fünften Umfang.
Raum, Ablage-/Quellenwechsel, Aktualisierung, andere Exporte und Web-Dateiprüfung
bleiben während tatsächlicher Arbeit gesperrt. Die vorhandene Abbruchaktion
signalisiert denselben Worker und wartet beim Schließen/Shutdown auf dessen
wirkliches Ende; keine neue produktive Timer-/Threadverwaltung. Erst sein Join
liefert den bestätigten Ergebnisstatus. Katalog geschrieben/veröffentlicht bleibt
Fortschritt, während der letzte Datei- und Quellabgleich noch läuft.
Ergebnis zeigt volle Identität, Metadaten-/Medienzahl, Ausgabepfad,
Inventarfingerprint, Katalogrohhash und Ort der nativen Zwischenkopie.
Native Quellvollständigkeit bleibt getrennt von nicht bestätigter Medienabdeckung,
Zustellung und Originalfreigabe. Beginn/Fehler/Abbruch entfernen alte Erfolgsdetails.

Der Auftrag hält die native Quellablage, ihre exklusive Teilnehmerbindung und
die separate Zielarchivbindung bis zur tatsächlichen Rückkehr. Zunächst entsteht
der bestehende geprüfte Teilnehmerexport unter
`localtake/native-exports/recording-<nativer Fingerprint>` im Ziel. Dieser
unveränderte native Zwischenbestand bleibt für Wiederholung und Diagnose erhalten
und wird vom Web-Katalogscanner übersprungen. Das verursacht zusätzlich zu den
Web-Ausgabedateien Speicherbedarf für das native Paket; keine automatische
Bereinigung. Beschädigte/leere oder nicht inline prüfbare bekannte Zusatzmetadaten
werden im nativen Paket erhalten, aber nicht als Web-Archiv veröffentlicht.

Die Web-Ausgabe enthält flache, mit der vollständigen Teilnehmer-ID versehene
WAV-/MP4-Namen, bytegleiche bekannte Originalmetadaten sowie den nativen Abschluss
und seine Audio-/Video-Timelines als Provenienz. Ein separater Formatadapter
schreibt `<participantId>.timeline.json` mit Webformat 1 und den tatsächlichen
Medien-/lokalen Startzeiten und Dauern. Keine neue Sitzungsmitgliedschaft,
gemeinsame Schnittzeitachse oder angewandte Drift-/Latenzkorrektur.

Die Kopie und das Rücklesen verwenden 64-KiB-Puffer; Medien erhalten geordnete
16-MiB-SHA256-Chunkbelege. Metadaten erhalten ihren vollständigen SHA256.
Der Katalog enthält das explizite Profil `json-canonical-ordinal-v1`, die native
Inventardeklaration und Originaldeskriptoren; Originalmedien werden nicht in die
Web-Ausgabe übernommen oder gelöscht. Vor flachen Web-Zieldateien werden die bestehenden
Katalog-/Descriptor-/Fingerprintbudgets geprüft, Metadaten höchstens 8 MiB je
Datei und 16 MiB zusammen. Die vorangehende native Paketerzeugung hat eigene
Budgets und kann bereits früher abbrechen.

Alle veröffentlichten Dateien werden zweimal erneut gelesen und die Originale
einschließlich bekannter Metadaten nochmals gescannt. Erst danach wird
`<participantId>.archive.json` ohne Ersetzen veröffentlicht und mit dem normalen
Web-Dateiprüfer abschließend gegen die tatsächlichen Dateien geprüft. Erfolg
kommt erst nach diesem tatsächlichen Dateiende. Eine späte Abbruchanforderung
nach dem letzten Commit-Check wartet diesen Abschluss ab; vor ihm bleiben
bestätigte Teildateien zur Wiederholung erhalten. Prozessabbruch kann zusätzlich
eigene temporäre Dateien hinterlassen, die keine Katalogbestätigung darstellen.

Wiederholung desselben Snapshots erhält Bytes und Dateiänderungszeiten. Geänderte
vorhandene Dateien oder Kataloge werden erhalten und ergeben Konflikt. Ein neuer
Inventarfingerprint, etwa nach Abschluss eines zuvor partiellen Takes, ersetzt
den alten Webbeleg nicht; dafür ist ein anderes ausdrücklich gewähltes Ziel
erforderlich. Das ist unveränderliche Snapshotveröffentlichung, noch kein
automatisches Aktualisieren bestehender Webarchive.

Der zurückgegebene aktuelle Dateibeleg bestätigt Inventarfingerprint und gelistete
Dateihashes. Seine `coverageVerified`, `originalsVerified`, `deliveryVerified` und
`retirementAllowed` bleiben false; `sourceComplete` ist die getrennte native
Quellangabe. Der Webleser kann den Beleg und seine Dateien als Bibliotheksbestand
verwenden und mit geprüfter Timeline erneut exportieren, ohne Rohsegmente zu
lesen. Übernahme allein aus diesen abgeleiteten Webarchiven, Originalfreigabe
und ein vollständiger Sitzungsbeleg bleiben offen. Der getrennte Rohoriginalimport
benötigt die tatsächlichen Originale. Kooperative Bindungen und Lesepässe schützen nicht vor allen
fremden Dateisystemrennen; blockierende I/O hat keine harte Abbruchfrist.

### Expliziter Abgleich mit vorhandenen nativen Originalen

`Archive::check_web_archive_originals(recordingId, participantId, webArchive,
path, catalogFile, cancel, progress)` bindet einen Web-Snapshot ausdrücklich an
den gewählten lokalen Teilnehmerbestand. Beide bereits geöffneten Archivbesitzer
und eine exklusive Quellteilnehmerbindung bleiben bis zur tatsächlichen Rückkehr
erhalten. Quelle und Web-Dateien dürfen im selben Archiv liegen. Kern und CLI
benötigen nur `originals`; Slint bindet diesen zusätzlichen Abgleich über denselben
Dateibesitzer wie Exporte und reine Web-Dateiprüfung an. Die reine Dateiprüfung
ändert ihren Umfang nicht.

```powershell
target/debug/examples/web_archive_originals_check.exe EXISTING_SOURCE EXISTING_WEB ROOM TAKE PARTICIPANT.archive.json RECORDING_ID PARTICIPANT_ID
```

Slint verwendet „Web-Export mit Originalen abgleichen“ beim ausdrücklich gewählten
Originalbestand und Export-/Web-Archivordner. Der bereits angezeigte relative
`Native-Archiv/Aufnahme-<UTC-Start>-<ID-Präfix>`-Pfad wird vollständig an den Actor
übergeben und dort gegen die geladenen vollen IDs und Aufnahmemetadaten geprüft.
Keine automatische Erstauswahl oder Suche nach anderen Webpfaden. Anders benannte
CLI-/Webarchive bleiben über die allgemeine Kern-/CLI-API prüfbar. Derselbe Ordner
für Originale und Web-Dateien ist beim Abgleich zulässig; Medienexporte behalten
ihre getrennte Zielablage. Der Webordner wird erst im tatsächlichen Dateithread
geöffnet und bis zur Rückkehr gehalten; bei derselben kanonischen Wurzel wird
der vorhandene Archivbesitzer wiederverwendet.

Fortschritt einschließlich letzter Katalogbindung ist kein Erfolg. Abbruch,
Fensterende und abgebrochenes asynchrones Warten behalten den echten Join;
Profil und Quellarchiv bleiben bis dahin gebunden. Erfolgsdetails nennen den
letzten tatsächlich gewählten Zielordner, relativen Pfad, volle IDs, Datei-/Byte-
zahlen, Quellvollständigkeit und beide Inventar-/Quellfingerprints samt Rohkataloghash.
Beginn/Fehler/Abbruch, Bestandsaktualisierung und Archivwechsel entfernen alte
Erfolgsdetails. Auswahl oder Exportziel dürfen später wechseln; das letzte
Ergebnis nennt weiterhin seinen eigenen Ordner und seine IDs. Keine neue
Originalübernahme, Zustellungs- oder Löschberechtigung.

Beide Wurzeln müssen existieren; fehlende Quellnamensräume werden nicht angelegt.
Der Katalog muss die vollständigen gewählten Aufnahme-/Teilnehmer-IDs tragen.
Ein gleiches zwölfstelliges Pfadpräfix reicht nicht. Die erwartete Dateiliste
entsteht ausschließlich aus dem frischen nativen Scan und dessen bekannten
Rohmetadaten: bestätigte Medien, Aufnahme-/Spur-/Epochenmetadaten, Segmentbelege,
vorhandener Abschluss sowie kanonische Clock-/Event-Dateien. Der Katalog kann
diese Lesemenge nicht erweitern. Fehlende, zusätzliche, doppelte oder abweichende
Originaldeskriptoren werden abgewiesen. Bekannte leere/ungültige oder außerhalb
des Inline-Prüfbudgets liegende Zusatzdaten ergeben keinen Erfolg.

Die native normalisierte Inventarprojektion einschließlich Quellvollständigkeit,
Abdeckungsangabe, Fehlern und Warnungen muss übereinstimmen; Spur-/Segmentlisten
werden für den Vergleich nach voller Identität sortiert. Das ist ein begrenzter
Abgleich passender nativer Snapshots, keine allgemeine Importzusage für jeden
Webbestand. Unterstützte Legacy-/kanonische Fingerprintprofile werden weiterhin
exakt geprüft. Alle erwarteten Rohdateien werden zweimal mit 64-KiB-Puffer gegen
Größe/SHA256 gelesen. Web-Ausgabedateien werden vor und nach diesem Abgleich mit
der bestehenden zweifachen Dateiprüfung geprüft. Danach werden nativer Scan und
Metadatenplan erneut aufgebaut und der ursprüngliche Katalog bytegleich gebunden.
Ein Auftrag liest die Katalogrohbytes dadurch höchstens sechsmal, je höchstens
8 MiB, insgesamt höchstens 48 MiB; die bisherigen Listen-/Metadaten-/nativen
Segmentbudgets gelten unverändert. Das ist ein ausdrücklicher Dateiauftrag,
kein zusätzlicher Hintergrundscan oder schneller Metadatenabruf.

`originalFileHashesVerified` und `sourceInventoryMatches` bestätigen die beobachtete
Übereinstimmung dieses lokalen Bestands. Ergebnis nennt nativen Quellfingerprint,
Datei-/Bytezahlen, nicht übernommene unbestätigte Reste und `sourceComplete`.
Der eingebettete reine Web-Dateibericht behält `originalsVerified=false`;
Medienabdeckung der abgeleiteten Ausgaben, Zustellung und `retirementAllowed`
bleiben auch im neuen Bericht false. Zusammen geänderte Dateien/Kataloge sind
dadurch nicht authentifiziert. Keine Originalübernahme, neue Sendequelle,
Sitzungsmitgliedschaft oder Löschberechtigung. Außer den bestehenden
kooperierenden Sperrdateien wird nichts geschrieben, kein Prüfergebnis dauerhaft
gespeichert. Abbruch/Fehler liefern keinen Erfolg und erhalten sämtliche Daten.
Blockierende Scans/I/O haben keine harte Abbruchfrist; Lesepässe/Sperren ergeben
keine universelle Snapshot-/Stromausfallgarantie.

### Explizite Dateihashprüfung eines Web-Archivbelegs

`Archive::check_web_archive_files(path, catalogFile, cancel, progress)` prüft auf
ausdrücklichen Aufruf die im Archivbeleg gelisteten Ausgabedateien. Der CLI-Weg
benötigt nur das Kernfeature `originals`, ein bereits vorhandenes gewöhnliches
Archiv und dessen freigegebene native Archivbindung:

```powershell
target/debug/examples/web_archive_check.exe EXISTING_ARCHIVE ROOM TAKE PARTICIPANT.archive.json
```

Die blockierende API gehört auf einen besessenen Dateiarbeiter und ist inzwischen
auch in Slint angebunden. Öffnen/Aktualisieren der Übersicht führt weiterhin
keine Medienprüfung aus. Der CLI öffnet keine Geräte, Profile oder Netzwerkverbindungen.
Die Archivöffnung verwendet ihre bestehende kooperierende Sperrdatei;
die Prüfung schreibt keine Dateien und speichert kein dauerhaftes Prüfergebnis.

Der Leser prüft dieselben Katalog-/Identitäts-/Descriptorbedingungen wie die
Entdeckung, zusätzlich einen einzelnen sicheren Raumnamen bis 255 UTF-16-Einheiten.
Nur `.archive.json` wird angenommen; Transferbelege sind keine lokalen Dateiquellen.
Für Medien werden Größe und geordnete 16-MiB-Chunkhashes, für kopierte Metadaten
Größe und SHA256 geprüft. Fester 64-KiB-Lesepuffer; keine Aufnahmegröße im Medien-RAM.
Metadatenausgaben müssen eindeutige Dateinamen haben und bleiben auf 8 MiB je Datei/
16 MiB insgesamt begrenzt. Katalog-/Dateilistenbudgets der Entdeckung gelten weiter.
Die Hashprüfung dekodiert keine Container und prüft keine Frame-/Sampleabdeckung.
Die unter `originals` aufgeführten Quellpfade werden nicht geöffnet.

Alle gelisteten Dateien werden zweimal vollständig geprüft, damit Änderungen an
früheren Ausgaben während späterer Prüfungen auffallen. Abschließend muss derselbe
Katalog bytegleich vorliegen. Das Ergebnis bindet seine Rohbytes mit `catalogSha256`
und nennt die tatsächlich geprüften Datei-/Bytezahlen. Sichere Pfadabschnitte,
Dateigröße und Änderungszeit werden um das Lesen geprüft. Abbruch je 64-KiB-Block,
Datei und Prüfphase; begrenztes JSON-Lesen/-Parsen kann Abbruch verzögern. Keine
harte Frist für blockierende OS-I/O. Fremde Schreiber können Beobachtungen weiterhin
überholen; zwei Lesepässe sind keine universelle Dateisystem-Snapshotgarantie.

`listedFileHashesVerified` bestätigt nur die Übereinstimmung der beobachteten
Dateien mit diesem Beleg. Null gelistete Dateien ergeben ausdrücklich Zähler null;
erklärte Vollständigkeit bleibt `declaredComplete`. `inventoryFingerprintVerified`
wird nur nach der folgenden exakten Hashübereinstimmung true. `coverageVerified`,
`originalsVerified`, `deliveryVerified` und `retirementAllowed` bleiben false.
Zusammen geänderte Dateien/Belege werden dadurch nicht authentifiziert.
Keine Import-/Sendequelle, neue Originalfreigabe oder Umwertung der Slint-Übersicht.
Fehler/Abbruch liefern keinen Erfolgsbericht und reparieren oder löschen nichts.

### Web-Inventarfingerprintprofile

Neue Web-Archivkataloge aus `exportSession` tragen
`fingerprintProfile: "json-canonical-ordinal-v1"`. Der native Prüfer unterstützt
dieses Profil ausdrücklich. Er sortiert tracks nach epochId und segments nach
`trackId/epochId/sequence` als String ordinal; sämtliche Objektschlüssel der
Hashhülle und ihrer Unterobjekte sortiert er nach UTF-16-Codeeinheiten. Auch
numerische Schlüssel sind hier lexikalisch sortiert (10 vor 2). Arrays behalten
nach der äußeren Spur-/Segmentsortierung ihre Reihenfolge. Zahlen und Strings
folgen den nachfolgend beschriebenen JavaScript-Regeln; UTF-8/SHA256 bindet die
Ausgabe. Keine sprachabhängige Kollation oder Abhängigkeit von der gespeicherten
Objekt-Einfügereihenfolge. Sortier-UUIDs bleiben kanonisch kleingeschrieben.

Der Webclient verwendet für dieses Profil einen begrenzten Serializer; Native
verwendet dieselben bestehenden Rohwert-/Zahlenfunktionen mit expliziter
Schlüsselsortierung. Der Prüfbericht nennt `fingerprintProfile` bei diesem Profil.
Ohne das Feld bleibt die bisherige Berichtsdarstellung erhalten. Ein unbekannter
oder null-Profilwert wird abgewiesen; es gibt kein stilles Zurückfallen auf eine
andere Hashmethode. Discovery meldet einen Belegfehler und bleibt ungeprüft.
Neue profilierte Belege benötigen Leser mit dieser Profilunterstützung; frühere
Versionen können sie ablehnen. Das betrifft die Belegprüfung, die Ausgabedateien
bleiben erhalten. Die neuen Leser unterstützen weiterhin unprofilierte Belege.

Das Profil verwendet die UTF-16-Schlüsselordnung und Primitive-Darstellung aus
[RFC 8785](https://www.rfc-editor.org/rfc/rfc8785.html). Es ist ein benanntes
LocalTake-Inventarprofil, kein allgemeiner RFC-/I-JSON-Validator: etwaige doppelte
Schlüssel in Roh-JSON folgen wie beim JSON-Lesen ihrer letzten Belegung. Strings
werden nicht Unicode-normalisiert. Die vorangestellte Strukturprüfung gilt weiter.

Neue Webarchive schreiben dieses Profil. Wiederholte unprofilierte Archive behalten
ihr bisheriges Profil und ihren Hash. Nach bereits erfolgter Rohsegmentfreigabe
prüft der Webexport Dateien/Timeline und verwendet den verifizierten Archivbeleg
auch nach geänderter Default-Kollation; ein redundanter Exportmarker kann erneut
gesichert werden. Archiv- und Transferbeleg desselben unveränderten Bestands werden
profilübergreifend zu einem Bibliothekseintrag zusammengeführt. Alte Exportmarker
und Transferquittungen verwenden weiterhin ihre bisherige Hashprojektion.
`saveCatalog` vergleicht nach dem Schreiben den gesamten zurückgelesenen Beleg
mit dem geplanten JSON, einschließlich Profil und Dateideskriptoren.

Web: höchstens 4.000.000 besuchte Werte bzw. unmittelbare Containereinträge,
32 Ebenen und 256 MiB serialisierte UTF-8-Hashdaten. Native bleibt beim kleineren
unten genannten Budget. Ein gültiger großer Webbeleg kann daher weiterhin
außerhalb der nativen Unterstützung liegen. Keine neue vollständige Formatparität.

#### Bestehende Belege ohne Profilfeld

Vor den Dateilesepässen berechnet der Prüfer einen Kandidaten für genau die
JSON-Hülle aus `storage/store.ts::inventoryFingerprint`: recording, sortierte
tracks/segments, complete, issues und warnings (fehlend/null wird `[]`).
`coverageVerified` und zusätzliche Inventarfelder gehören wie im Web nicht dazu.
Die vorangestellte native Strukturprüfung bleibt Voraussetzung; die Berechnung
erweitert das unterstützte Metadatenschema nicht.
Der Kandidat muss dem gespeicherten SHA256 exakt entsprechen. Andernfalls gibt es
keinen Erfolgsbericht, auch wenn alle gelisteten Dateien richtige Hashes haben.
`Fingerprint` bedeutet fehlende Bestätigung im unterstützten Profil und behauptet
keinen Schaden an Medien. Der finale Katalog muss weiterhin bytegleich sein.

Die Legacy-Berechnung verwendet geliehene JSON-Rohwerte und erhält die Eigenschafts-
reihenfolge. Integerindex-Schlüssel erscheinen numerisch zuerst, doppelte Schlüssel
behalten ihre erste Position und ihren letzten Wert. Zahlen werden aus dem
Originaltoken als binary64 gelesen und mit dem optionalen, exakt gepinnten
`ryu-js 1.0.3` formatiert; keine typisierte Neuordnung von Recording/Track und keine
globale Änderung an serde-Mapreihenfolge oder Zahlenformat. Referenzen:
[JSON.stringify](https://tc39.es/ecma262/multipage/structured-data.html#sec-json.stringify),
[Eigenschaftsreihenfolge](https://tc39.es/ecma262/multipage/ordinary-and-exotic-objects-behaviours.html#sec-ordinaryownpropertykeys)
und [ryu-js 1.0.3](https://docs.rs/ryu-js/1.0.3/ryu_js/).
Die unveränderte Abhängigkeitsquelle enthält die Lizenztexte; für diese Verwendung
ist die angebotene BSL-1.0 gewählt. Kein JS-Laufzeitsystem, keine Lizenzzahlung.

Dieses bisherige Webverfahren sortiert mit `localeCompare`, ohne die Umgebungssprache im Beleg zu
speichern. Deren [Kollation](https://tc39.es/ecma402/#sec-string.prototype.localecompare)
ist umgebungsabhängig. Native versucht deshalb ausdrücklich nur stabile ordinale
Sortierung kanonischer kleingeschriebener UUID-Schlüssel, bei Segmenten als
`trackId/epochId/sequence`-String (also 10 vor 2). Nur ein tatsächlich gleicher
gespeicherter Hash bestätigt diesen Kandidaten. Abweichende gültige Web-Kollationen
können ohne Bestätigung bleiben; keine allgemeine Sprach-/Browserparitätsgarantie.

Zusätzlich zum 8-MiB-Kataloglimit: höchstens 250.000 besuchte Werte, 32 Ebenen,
250.000 unmittelbare Containereinträge und 8 MiB serialisierte Hashdaten.
Nicht endliche Zahlen, alleinstehende UTF-16-Surrogate und nicht kanonische
Sortier-UUIDs werden nicht bestätigt. Abbruch vor jedem Wert/Schreibblock und beim
Schlüsselaufbau; begrenztes JSON-Parsen und Sortieren haben keine harte Abbruchfrist.
Die Metadatenentdeckung bleibt unverändert leichtgewichtig und ungeprüft.
Bestätigung ist weder Signatur/Authentifizierung noch Medienabdeckung, Original-
quellprüfung, Zustellungsnachweis oder Erlaubnis zum Löschen.

### Slint-Auswahl und Besitz der Web-Dateiprüfung

„Web-Archivdateien prüfen“ hat eine eigene Auswahl mit festem Platzhalter.
Nur lesbare Archivbelege erscheinen darin; Transfer-/fehlerhafte Belege bleiben
in der allgemeinen Übersicht sichtbar. Vollständige Aufnahme-/Teilnehmer-IDs,
Raum-/Takepfad und Katalogdatei bilden zusammen die Auswahl. Umordnung erhält
sie; entfernter/ungültiger Eintrag, geänderter Pfad oder Ablagewechsel löscht sie.
Keine automatische Erstauswahl und kein Exportziel erforderlich. Diese Auswahl
wird keine Original- oder Sitzungsquelle für Export und Senden.

Der Raumautomat verlangt getrennten Raum, verfügbare Ablage und passenden Eintrag
mit vollständiger Identität. Der tatsächliche Prüferbericht muss anschließend
dieselben Aufnahme-/Teilnehmer-IDs tragen. Prüfung und alle vier Exportumfänge
teilen denselben Dateibesitzer mit genau einem aktiven Auftrag. Die bisherige
Join-/Abbruchlogik ist dafür gemeinsam herausgezogen, keine zweite Threadverwaltung.
Profil und Archiv bleiben bis zum wirklichen Dateiende gebunden, auch bei
abgebrochenem Warten, Shutdown, Drop und Threadfehler. Raum-/Ablagewechsel,
Aktualisierung und andere Dateiarbeit werden währenddessen gesperrt. Kein neuer
produktiver Timer; UI-Zustand verwendet den vorhandenen Watch-Kanal.

Fortschritt ist noch kein Erfolg. Erst tatsächlicher Join liefert geprüfte
Datei-/Bytezahlen und vollständige Identität unter „Letzte Dateiprüfung“.
Bestätigter Inventarfingerprint, erklärte Vollständigkeit, ungeprüfte Medienabdeckung
und fehlende Originalfreigabe bleiben ausdrücklich getrennt. Dies ist eine vergangene
Beobachtung, kein dauerhaft gültiger Integritätsmarker. Fehler/Abbruch entfernen
ein früheres Ergebnis; Aktualisieren und Ablagewechsel leeren den Prüfstatus.
Die Metadatenübersicht behält ihre ungeprüften Integritäts-/Fingerprintflags.

## Nativer Audioexport aus bestätigten Originalen

`Archive::export_audio` ergänzt einen lokalen Audioexport im gemeinsamen Rust-Kern.
Der explizite CLI-Einstieg ist nach dem Workspace-Build verfügbar:

```powershell
target/debug/examples/audio_export.exe SOURCE_ARCHIVE EXISTING_DESTINATION RECORDING_ID PARTICIPANT_ID
```

Quelle und Ziel sind gewöhnliche lokale Verzeichnisse. Das Ziel muss bereits
existieren und außerhalb der Originalablage liegen. Der CLI öffnet die Quelle
exklusiv; ein bereits geöffneter Archivbesitzer muss für diesen separaten Prozess
geschlossen sein. Der Slint-Client verwendet dieselbe Kern-API am bereits
geöffneten Archiv, auf einem bis zum tatsächlichen Ende besessenen I/O-Arbeiter.

Der Export sperrt gegen aktive Capture-/Segmentbesitzer und prüft den vorhandenen
Bestand. Nur Segmente derselben Spur/Epoche mit exakt folgender Sequenz und
angrenzenden Samplepositionen werden zusammengeführt. Lücken oder fehlende
Sequenzen beginnen eine neue Datei, Überlappungen führen zum Konflikt. Epochen,
Raten und Kanalzahlen bleiben getrennt. Vor der RIFF-Größengrenze wird mit
Integerarithmetik eine weitere WAV begonnen. Alle F32-Bits bleiben erhalten;
keine Stilleinfügung, Mischung, Taktanpassung oder automatische Schnittkorrektur.

Der Kern erwartet die bestehende 56-Byte-IEEE-F32-WAV-Struktur von LocalTake,
keinen allgemeinen WAV-Konverter. Header, Größen, Samplezahl und vollständiger
Originalhash werden beim Kopieren erneut geprüft. Medienpuffer 64 KiB;
Berichts-/Timeline-Serialisierung mit 8-MiB-Grenze ohne zweite vollständige
JSON-Kopie. Originalinventar und Planung behalten ihre bestehenden begrenzten
Metadatenlisten. Source-/Zielleases verhindern kooperierende konkurrierende
Schreiber. Nach dem Kopieren wird der Quellbericht erneut geprüft.

Abgeleitete Dateien entstehen unter `audio-<Berichtsfingerprint>` im Ziel.
Staging, Dateisynchronisation, Hash-Rücklesen und Veröffentlichung ohne Ersetzen
gehen dem letzten `audio-timeline.json` voraus. Wiederholung verifiziert gleiche
Dateien; veränderte Ausgaben oder Marker bleiben erhalten und werden als Konflikt
gemeldet. Keine automatische Reparatur oder Löschung. Prozessabbruch kann eigene
Stagingdateien hinterlassen; ein neuer Lauf kann bestätigte Ausgaben wiederverwenden.
Die verwendete `tempfile`-Veröffentlichung überschreibt nicht, ist aber nicht auf
jedem Dateisystem atomar; Prozessabbruchtests zertifizieren keinen Stromausfall.

Die Timeline trägt `scope: "audio"`, Quellvollständigkeit, Prüfprobleme,
unbestätigte Bestände, ursprüngliche Spuren/Uhrabbildungen, Samplebereiche und
Ausgabehashes. Bekannte Videospuren stehen in `omittedTracks`, Zusatzereignisse
werden noch nicht kopiert (`auxiliaryCopied: false`). Dies ist kein vollständiger
Web-Archiv-/Sitzungsexport oder Beleg zur Originalfreigabe. Originale bleiben
unverändert erhalten. MP4-Remux, Teilnehmerpaket und Web-Katalog sind getrennte,
inzwischen implementierte Aufträge; dieser Audioauftrag bleibt ohne sie.
Originalfreigabe bleibt offen.

Abbruch wird zwischen Prüfphasen und 64-KiB-Kopier-/Hashblöcken geprüft. Eine
laufende Originalprüfung wird abgewartet. Die abschließende begrenzte
Markerveröffentlichung wird nach ihrem Beginn zu Ende geführt; eine spätere
Abbruchanforderung meldet einen bestätigten Abschluss nicht als ungesichert.
Nachweise und reale Prüfgrenzen im Audioexport-Abschnitt von
[Verifikation](verification.md). Keine neue Abhängigkeit oder Geräteanbindung.

Primärquellen: [RIFF-Größenfelder](https://learn.microsoft.com/en-us/windows/win32/xaudio2/resource-interchange-file-format--riff-)
und `tempfile` 3.27.0 `src/file/mod.rs`, Dokumentation zu `persist_noclobber`.

### Audio-/Video-/Aufnahmeexport in Slint und Besitz der Dateiarbeit

Nach dem Trennen des Raums lassen sich die Bestandsliste aktualisieren, ein
lesbarer Aufnahme-/Teilnehmerbestand und ein vorhandener Zielordner auswählen.
Unter Windows verwendet das Exportziel denselben besessenen Systempicker wie
die Originalablage, mit eigenem Titel. Die Zielwahl ändert nicht die gespeicherte
Originalablage. Andere Plattformen haben bis zu ihrem Pickeradapter ein
Pfadfeld; daraus folgt noch keine Plattformabnahme.

Die Oberfläche übergibt die vollständigen Aufnahme-/Teilnehmer-UUIDs. Bei
umgeordneter Liste bleibt diese Auswahl erhalten; verschwundener Bestand oder
andere Originalablage löschen die Auswahl. Ein fester Eintrag „Bestand auswählen …“
verhindert dabei die automatische Auswahlkorrektur des ComboBox-Widgets.
Fehlerhafte Aufnahmemetadaten
bleiben in der Bestandsübersicht sichtbar, sind aber kein auswählbares Exportziel.
Die Liste ist weiterhin nur eine Metadatenübersicht; erst der Export prüft die
Originale vollständig. Der Raumautomat prüft Identität, vorhandenen Eintrag,
getrennten Raum und absolutes Ziel zusätzlich zu den UI-Sperren.

Audio, Video und der gemeinsame Aufnahmebestand haben getrennte Startaktionen,
aber genau einen gemeinsamen Exportauftrag mit explizitem Umfang im Raumautomaten. `Command::Export`
enthält `ExportKind` und vollständige IDs; `Snapshot.export` hält Format und
Ergebnis. Die Oberfläche zeigt WAV-/MP4-Ergebnis und jeweils ausgelassene Spuren
oder Medien-/Metadatenanzahl für den Aufnahmebestand passend zum tatsächlichen
Auftrag. Alle drei Aktionen bleiben während laufender Dateiarbeit gesperrt;
der Abbruch gilt für denselben Besitzer.

Genau ein benannter Exportthread hält das gemeinsame Archiv und Profil. Während
dieser Arbeit weist der Raumautomat andere Arbeits-/Ablage-/Raumkommandos ab.
Abbruch ist eine Anforderung, keine frühzeitige Freigabe. Das Fenster bleibt
während der Arbeit bedienbar; Statusmeldungen verwenden den vorhandenen
Latest-State-Kanal ohne Medienkopien oder zusätzliche UI-Timer. Der Rückweg
enthält nur eine kleine Zusammenfassung, nicht die ganze Timeline.

Schließen, Shutdown oder geschlossener Befehlskanal setzen den Abbruch und
warten auf das tatsächliche Threadende, bevor das Profil freigegeben wird.
Ein abgebrochenes asynchrones Warten behält denselben Join. Der letzte begrenzte
Markercommit darf eine späte Abbruchanforderung überholen und wird dann als
Erfolg ausgewiesen. UI zeigt ausdrücklich Teilbestand und bei Einzelmedien
ausgelassene Spuren/fehlende Zusatzdaten; beim Aufnahmeexport den Teilnehmerumfang,
Metadatenanzahl und ungültige Rohbelege. Ein Konflikt erhält die veränderte Ausgabe und zeigt für
diesen Lauf keinen bestätigten Ausgabeordner. Hängende Betriebssystem-I/O kann
auch das Beenden verzögern; es gibt dafür keine harte Abbruchfrist.

## Videoexport im Kern und CLI

`Archive::export_video` und `video_export.exe` exportieren Video-/Bildschirmspuren
ohne Neukodierung:

```powershell
target/debug/examples/video_export.exe SOURCE_ARCHIVE EXISTING_DESTINATION RECORDING_ID PARTICIPANT_ID
```

Der separate CLI benötigt die geschlossene Originalablage; der Slint-Auftrag
verwendet dieselbe API am vorhandenen Archivbesitzer. Ziel
ist wie beim Audioexport ein vorhandenes gewöhnliches Verzeichnis außerhalb
der Originalablage. Quell-/Zielleases, synchronisierte und zurückgelesene
Ausgaben, Veröffentlichung ohne Ersetzen und letzte Markerprüfung nutzen die
gemeinsamen Export-I/O-Funktionen. Wiederholung prüft bestehende Dateien;
veränderte Ausgaben oder Marker bleiben als Konflikt erhalten. Originale werden
nicht freigegeben oder gelöscht.

Dieses erste Profil verarbeitet flache MP4s mit genau einer AVC-Spur,
Mikrosekunden-Timescale, vier Byte langen NAL-Längen und genau einem SPS/PPS.
Editlisten, Transformationen, externe Datenreferenzen, nicht unterstützte
Boxen, fragmentierte MP4s, andere Timescales und Frame-Umsortierung werden
ausdrücklich abgewiesen. Das ist kein allgemeiner MP4-Konverter und noch keine
vollständige Abnahme aller vom Webclient erzeugten MP4-Varianten.

Jedes Quellsegment wird mit einem 64-KiB-Puffer auf eine eigene temporäre
Datei kopiert und dabei vollständig gegen seinen Originalhash geprüft.
Nur diese Arbeitskopie liefert die weiterverarbeiteten Pakete. Ein begrenzter
Containerindex prüft Boxgrenzen, Tabellenlängen, Offsets innerhalb von `mdat`,
Anzahl/Dauer/Synchronmarken und Konfiguration. Er übergibt keine unbestätigten
Tabellenzahlen an den Parserallocator der Bibliothek. Zusätzlich werden
NAL-Grenzen, IDR-/Sync-Bezug und Inband-Parametersätze geprüft. Das ersetzt
keine vollständige H.264-Konformitäts- oder unabhängige Dekoderprüfung.

Nur exakt nächste Sequenzen mit angrenzenden Medienpositionen und gleicher
Konfiguration werden zusammengeführt. Lücken, Sequenzsprünge, Epochen,
Konfigurationswechsel und Ressourcenobergrenzen ergeben getrennte Dateien;
Überlappungen führen zum Konflikt. Keine Füllbilder oder geschätzte Korrektur.
Relative Zeitstempel und Paketbytes bleiben erhalten; die ursprüngliche Position
steht in `video-timeline.json` samt Originalspuren/Uhren, Quellstatus und Hashes.
Ausgaben beginnen jeweils bei null. Scope ist ausdrücklich Video, Audio wird
als ausgelassen aufgeführt, Zusatzdaten sind noch nicht kopiert. Kein
Sitzungs-/Web-Archiv- oder Originalfreigabebeleg.

Ressourcengrenzen dieses Profils: 64 MiB Nutzlast und 100.000 Frames je
Ausgabegruppe, höchstens 16 MiB je Access Unit und 4 MiB `moov`; Metadatenmarker
weiter 8 MiB. Vor Überschreitung beginnt an der nächsten Segmentgrenze eine
neue Ausgabe. Bereits ein zu großes einzelnes Segment wird abgewiesen.
Der Bibliotheks-Chunkpuffer bleibt dadurch innerhalb der Nutzlastgrenze;
Arbeitskopien liegen auf dem Datenträger. Vorhandene begrenzte Inventar-/
Metadatenlisten kommen hinzu. Version-1-Dauern und 64-Bit-Chunkoffsets sind im
Profil vorgesehen; echte Dateien über 4 GiB, volle/langsame/entfernte Datenträger
und Stromausfall bleiben ungetestet.

Nach Remux werden der tatsächliche Container, alle Paketbytes, Zeiten und
Synchronmarken zurückgelesen. Vor dem letzten Marker erneute Quellprüfung.
Abbruch zwischen Kopierblöcken, Paketen und Phasen; eine laufende Inventarprüfung
wird abgewartet. Nach Beginn des letzten begrenzten Markercommits kann ein
später Abbruch den bestätigten Abschluss nicht mehr zurücknehmen. Prozessende
kann eigene temporäre Dateien zurücklassen; Retry verifiziert wiederverwendbare
kanonische Ausgaben. Dateisync ist keine universelle Stromausfallgarantie.

Die Slint-Videosteuerung verwendet den gemeinsamen besessenen Exportauftrag.
„Video-/Bildschirmexport starten“ exportiert den ausdrücklich gewählten Bestand;
die Formatgrenze wird vor dem Start erklärt und bei nicht unterstützten Dateien
als Fehler angezeigt. Das ersetzt keine native Bildschirmaufnahme.
Gemeinsame Sitzungstimeline und Originalfreigabebelege bleiben offen;
die folgenden Abschnitte beschreiben Teilnehmer-
und Sitzungssnapshots mit bekannten Rohmetadaten. Nachweise in den Videoexport-Abschnitten von
[verification.md](verification.md).

Der optionale UI-Laufzeittest erzeugt zuerst eigene H.264-Dateien aus Canvas,
kopiert nur diese Testablage in ein weiteres eigenes Profil und führt echte
Slint-Callbacks durch den Raumautomaten aus. Wiederholung erhält Bytes und
Dateizeiten, ein absichtlich verändertes abgeleitetes MP4 bleibt als Konflikt
erhalten. Ein nur Audio enthaltender Bestand zeigt den fehlenden Videoscope;
anschließender Audioexport bleibt möglich. Die tatsächlichen Slint-MP4-Ausgaben
werden zusätzlich vom Web-Parser/-Dekoder geprüft:

```sh
node scripts/native-originals-smoke.mjs --video-export-ui
```

Ohne Flag bleibt die reine Format-/Recoveryprobe ohne Slint-Fenster ausführbar.
Mit Flag ist ein verfügbares Desktop-Fenstersystem und das gebaute Beispiel
`video_export_ui_smoke` nötig. Programmatische Callbacks in einer echten
Ereignisschleife ersetzen keine Pointer-/Tastatur-/Picker- oder Geräteabnahme.

## Gemeinsamer Aufnahmeexport im Kern, CLI und Slint

`Archive::export_recording` fasst die getrennten Audio-/Videoexporte und bekannte
Originalmetadaten eines ausdrücklich gewählten Aufnahme-/Teilnehmerbestands
zusammen. Die CLI benötigt wie die anderen Exportbeispiele die geschlossene
Originalablage und einen vorhandenen gewöhnlichen Zielordner außerhalb davon:

```powershell
target/debug/examples/recording_export.exe SOURCE_ARCHIVE EXISTING_DESTINATION RECORDING_ID PARTICIPANT_ID
```

Die blockierende API hält eine exklusive Aufnahmebindung über beide
Medienumfänge und das Kopieren der Metadaten. Sie verwendet dieselben Audio-/
Videoimplementierungen unter dieser bestehenden Bindung; die öffentlichen
Einzelaufrufe behalten ihre eigene Prüfung und Bindung. Kein neuer Codec,
Konverter, Netzwerkpfad oder Originalabbau.

Der deterministische Ordner `recording-<fingerprint>` enthält die bewährten
Audio-/Video-Unterordner mit ihren Timelines, `metadata/<Pfadhash>.json` und
zuletzt `recording-export.json`. Der gemeinsame Fingerprint bindet den vollen
Quellbericht und die geordnete Liste der Rohmetadatenbelege samt geparsten Daten. Ein gültiges,
sonst unbenutztes Ereignis kann dadurch nicht unbemerkt verändert werden.
Das Manifest nennt Originalpfad, Ziel, Größe, SHA256 und Validität jeder Kopie
sowie Belege aller Medien und beider Untertimelines.

Neue Teilnehmermanifeste verwenden `formatVersion:2` und die Fingerprintdomäne
`localtake-recording-export-v2`. Der neue Leser akzeptiert weiterhin Version 1 ohne
`parsed`. Ein erneuter Export erzeugt den Version-2-Snapshot unter neuem Fingerprint;
vorhandene Version-1-Ordner bleiben erhalten. Der Kompatibilitätstest konstruiert ein
Version-1-Paket mit dem bisherigen Rust-Serialisierer; er führt kein altes Binary aus.
Audio-/Video-Einzelexporte und ihre Timelineformate ändern sich dadurch nicht.

Schema-geprüfte Clock-, Ereignis- und Abschlussdateien erhalten zusätzlich
`parsed:{kind:"clock"|"event"|"completion",data:…}`. Ein Ereignis ist genau ein Objekt
nach dem bestehenden Web-Schema; unbekannte Ereigniseigenschaften bleiben erhalten.
Clock-ID muss zum Dateinamen passen, Abschlussidentitäten zur Aufnahme. Die Prüfung
verwendet dieselben Validatoren wie der native Aufnahmeabschluss. Größe und SHA256
der tatsächlich gelesenen JSON-Bytes müssen nochmals mit dem Rohdateibeleg stimmen;
eine Änderung dazwischen ergibt Konflikt. Geparste Daten sind an denselben Fingerprint
und Gesamtmarker gebunden. Maßgebliche Originale bleiben die bytegenauen Rohkopien.
Pflichtidentitäten, Spur-/Epochenmetadaten und Segmentbelege bleiben roh, nach ihrer
bestehenden Bestandsprüfung. Fehlerhafte oder außerhalb des Inlinebudgets liegende
Zusatzdaten erhalten kein `parsed`, bleiben kopiert und als ungültig/ungeprüft markiert.

Dies ist begrenzte Schemaauswertung, keine neue gemeinsame Uhr oder Qualitätsaussage:
auch eine schemagültige Clock mit null Samples, hoher Unsicherheit oder Drift null
kann vorliegen. Ein geparster Abschluss bestätigt allein keine Medienabdeckung.
`sourceComplete` stammt weiterhin aus der gesonderten Quellen-/Abdeckungsprüfung;
Mitgliedschaftsbeleg, Latenzkalibrierung und Originalfreigabe entstehen dadurch nicht.

Bekannte Metadaten umfassen Aufnahmeidentität, bestätigte Spur-/Epochenmetadaten
und Segmentbelege, vorhandenen Abschluss sowie kanonische UUID-JSON-Dateien unter
`clocks` und `events`. Interne Sperren/Sequenzreservierungen, unfertige Medien,
Transferbelege, Sitzungsroster und beliebige Zusatzdateien werden nicht kopiert.
Nicht lesbare oder umgeleitete Dateipfade werden abgewiesen. Beschädigte oder
leere bekannte Zusatzdateien und Abschlussreste bleiben bis 1.000.000 Bytes
als bytegenaue, ausdrücklich ungültige Belege erhalten. Kopiert bedeutet dabei
keine bestätigte Clock-Abbildung. Schema-/JSON-Prüfung bleibt bei 64 KiB; inline
eingebettete Ereignisse sind zusätzlich auf 64 Objekt-/Arrayebenen begrenzt, damit der
Gesamtmarker mit seinem äußeren Aufbau begrenzt lesbar bleibt. Diese Inlinegrenze
verschärft nicht die bestehende Aufnahmeabschluss-/Transferschema-Prüfung;
größere Rohdateien können als ungeprüfter Fehlernachweis kopiert werden.
Spur-/Identitätsmetadaten und bestätigte Medien müssen weiterhin regulär prüfbar
sein. Je Zusatzverzeichnis höchstens 4096 Einträge, höchstens 4 MiB serialisierte
Metadatenbeschreibungen **einschließlich geparster Daten** vor Zieldateien und
8 MiB Gesamtmanifest; viele einzeln gültige Zusatzdateien können deshalb gemeinsam
am Planbudget scheitern. Vorhandene Medienbudgets gelten
unverändert. Kopier-/Hashpuffer 64 KiB, keine Aufnahmegröße im Medien-RAM.

Jede Kopie wird gegen den zuvor ermittelten Hash geschrieben, synchronisiert
und am tatsächlichen Ausgabepfad geprüft. Nach allen Umfängen werden Quellbericht,
Metadatenliste und sämtliche Medien, Kopien sowie Untertimelines erneut geprüft.
Erst dann wird das gemeinsame Manifest ohne Ersetzen veröffentlicht und
zurückgelesen. Eine Wiederholung erhält identische Dateien und Dateizeiten;
veränderte vorhandene Dateien/Marker bleiben als Konflikt erhalten. Ein alter
Marker allein genügt daher niemals als aktueller Integritätsnachweis.
Abbruch/Prozessende kann bereits bestätigte Teilumfänge und temporäre Dateien
zurücklassen; Wiederholung prüft sie erneut. Nach Beginn des begrenzten letzten
Markercommits zählt ein später Abbruch als bestätigter Abschluss.

Scope bleibt **ein Teilnehmerbestand**, mit getrenntem Quellvollständigkeits-
und Metadatenstatus. Kein bestätigtes Sitzungsroster, automatischer Schnitt-
Import, Transfer-ACK oder Beleg zur Originalfreigabe. Originale bleiben erhalten.
Fehlende erwartete Teilnehmer lassen sich erst mit einem dauerhaften
Sitzungsmanifest zuverlässig ausweisen. Das separate Hostroster unten schafft
diese Grundlage; es ist noch nicht in den Teilnehmerexport eingebunden. Der separate
Sitzungssnapshot unten verwendet dieses Roster. Passende Originalfreigabebelege bleiben offen.

In Slint startet „Aufnahmebestand mit Metadaten exportieren“ diesen Umfang am
bereits geöffneten Archiv. Die volle Aufnahme-/Teilnehmeridentität, Zielwahl und
Offlineprüfung verwenden dieselben Regeln wie die Einzelmedienaktionen.
`ExportKind::Recording` verwendet denselben tatsächlichen Dateiarbeiter und
Join; keine zweite Exportpipeline oder zusätzlichen UI-Timer. Das Manifest wird
auf dem Dateithread auf eine kleine Zusammenfassung reduziert. Medien- und
Metadatenfortschritt bleiben getrennt; nur veröffentlichte Medien erhöhen den
Medienzähler. Kopierte Rohmetadaten oder Untertimelines bestätigen keinen
gemeinsamen Abschluss. Erst das tatsächliche Auftragsende liefert einen
bestätigten Ausgabeordner.

Das Ergebnis nennt Medienanzahl/-bytes, Quellvollständigkeit, bekannte
Metadatenanzahl und ungültige Rohbelege. Die Oberfläche erklärt vor dem Start
den einzelnen Teilnehmerumfang und die unbestätigte Sitzungszugehörigkeit;
Originale bleiben erhalten. Nach Fehler/Abbruch wird kein früherer Erfolgspfad
für den neuen Lauf angezeigt. Die vorhandene Video-UI-Probe mit
`--video-export-ui` prüft zusätzlich den gemeinsamen Slint-Auftrag mit gemischten
Medien, beschädigten/leeren Metadaten, Wiederholung und Metadatenkonflikt.
Die tatsächlichen Ausgaben werden anschließend unabhängig im Web dekodiert.
Synthetische Callback-/Dateiprüfung, keine Pointer-/Picker-/Sensorabnahme.

## Dauerhaftes Sitzungsroster am nativen Host

`Archive::remember_session` sichert den ersten vollständigen Teilnehmerstand
eines Takes als `local/<recordingId>/session.json`. Er verwendet das bestehende
Web-`sessionManifestSchema` mit strengeren Identitätsprüfungen: Format 1,
Aufnahme-/Raum-ID, UTC-`startedAt`, optionaler Raumname und höchstens 32 eindeutige
Teilnehmer mit vollständiger ID, Name und Host-/Gastrolle. Genau ein Host;
keine Nil-IDs. Die Teilnehmer werden nach ID sortiert. Erwartete Teilnehmer
ohne Originaldateien bleiben dadurch erhalten.

Der Raumautomat beobachtet authentifizierte Welcome-/Raumzustände. Nur der
verbundene eigene Host als aktuelles Archivziel darf das Roster für einen Take
schreiben, dem er selbst angehört. Gäste erzeugen kein Hostroster. Vorbereitung,
Aufnahme, Stop, Done und abgebrochene Vorbereitung sind unterscheidbare
Raumzustände, verwenden aber dieselbe eingefrorene Mitgliedschaft. Ein Roster
bestätigt keinen erfolgreichen Aufnahmestart. `startedAt` ist wie im vorhandenen
Webmanifest das gemeinsame Erstellungsdatum des Takes, kein Medienzeitanker.
Native Beobachtungen erfinden weder Dauer noch Empfangsbytes oder Abschlussstatus.
Vorhandene optionale Web-Felder werden geprüft und erhalten, aber nicht fortgeschrieben.

Die erste Speicherung verlangt Namen und Rollen aller erwarteten IDs im
Raumzustand. Fehlende Angaben werden nicht durch eine erfundene Gastrolle
ersetzt. Ein vorhandenes gültiges Roster bleibt bei später fehlenden Peers,
Umordnung, Umbenennung oder Fortschrittsmeldungen bytegleich mit gleicher
Dateizeit erhalten. Andere Mitgliedschaft, Raum-ID oder Erstellungsdatum für
denselben Take ergeben einen Konflikt. Ein fehlendes Roster lässt sich aus
einem erneuten vollständigen Zustand erzeugen; beschädigte/leere/zu große oder
anders zugeordnete Dateien werden erhalten und ausdrücklich abgewiesen.

Ein gewöhnlicher Aufnahmeordner, die bestehende Archivbindung und eine eigene
`session-roster.lock` schützen den Schreibvorgang. Begrenzte JSON-Datei bis
64 KiB, Synchronisierung der eigenen temporären Datei, Veröffentlichung ohne
Ersetzen, Dateisync und begrenztes Zurücklesen/Bytevergleich am echten Ziel.
Prozessende vor dem Commit kann eine temporäre Datei hinterlassen; Wiederholung
verwendet denselben kanonischen Namen. Sync/Prozessende sind keine universelle
Atomaritäts- oder Stromausfallgarantie.

Der bestehende Original-Dateiarbeiter erhält dafür einen schmalen weiteren
Auftrag. Ein Arbeiter je geöffnetem Hostraum, erst beim ersten zulässigen Roster
gestartet; keine neue Zeitschleife oder Medienkopien. Archiv, Profil und
Raumidentität bleiben auch beim abgebrochenen Warten im tatsächlichen Arbeiter
gebunden. Shutdown wartet denselben gespeicherten Join. Verschiedene Takes
werden nacheinander gesichert; gleiche Mitgliedschaft wird im Raum zwischengespeichert,
statt jeden Fortschritt erneut auf Disk zu schreiben. Während einer Speicherung
wartet die weitere Signalisierungsverarbeitung auf den Dateiarbeiter; blockierende
OS-I/O kann daher auch Reaktionen und Shutdown verzögern. Keine harte Frist.

`Archive::session` liest ohne fehlende Namensräume anzulegen;
`Archive::sessions` entdeckt höchstens 512 Rostereinträge in höchstens 1024
Takeordnern, ohne Medien zu hashen. Fehlerhafte Rosters bleiben als Einträge mit
Take-ID/Fehler sichtbar. Der Teilnehmerkatalog trennt sein Budget von höchstens
32 Teilnehmer-IDs vom Budget von 128 Einträgen je Takeordner; Roster, Sperre und
begrenzte Prozessreste belegen dadurch keine Teilnehmerplätze.
Öffnen, Bestandsaktualisierung und neue Hostbeobachtungen
füllen `Snapshot.archive.sessions`. Slint nennt erwartete Teilnehmer und solche
ohne lesbare Aufnahmemetadaten in der aktuellen Bestandsliste. Das ist keine
aktuelle Prüfung vorhandener Medien oder vollständiger Übertragung; nach
Änderungen lässt sich die Liste offline aktualisieren.

Das Roster ist lokales Koordinatorwissen, kein kryptografischer Empfangsbeleg,
Exportmarker oder Recht zur Originalfreigabe. Ein einzelner Teilnehmerexport
bleibt ausdrücklich ohne bestätigte Sitzungszugehörigkeit und kopiert dieses
Roster noch nicht. Der separate Sitzungssnapshot unten verbindet es mit frisch
geprüften Teilnehmerbeständen und weist fehlende/zusätzliche IDs aus.
Historische Bestände ohne Roster bleiben erhalten und ohne erfundene Vollständigkeit.

## Rostergebundener Sitzungssnapshot im Kern, in der CLI und in Slint

`Archive::export_session(recordingId, destination, cancel, progress)` ist ein
blockierender lokaler Export. `session_export` benötigt nur das Feature `originals`:

```powershell
target/debug/examples/session_export.exe SOURCE_ARCHIVE EXISTING_DESTINATION RECORDING_ID
```

Die CLI öffnet keine Geräte, Profile oder Netzwerkverbindung. Ziel muss ein
bestehendes gewöhnliches Verzeichnis außerhalb des Quellarchivs sein. Ein gültiges
gespeichertes Roster ist erforderlich; historische Bestände werden nicht anhand
zufällig vorhandener Teilnehmer zu einer angeblich vollständigen Sitzung ergänzt.

Der Aufruf hält die Rostersperre und alle vorhandenen erwarteten Teilnehmerbestände
in sortierter UUID-Reihenfolge exklusiv bis zur tatsächlichen Rückkehr. Laufende
Erfassung eines erwarteten Teilnehmers ergibt `Busy`, bevor Zieldateien entstehen.
Es gibt keine verschachtelte zweite Aufnahmesperre: Sitzung und Einzelteilnehmer
verwenden dieselbe private Exportimplementierung mit vorgeprüftem Snapshot.
Der öffentliche Teilnehmerexport bleibt bei leerem Medienbestand unverändert `Empty`.

Das deterministische `session-<fingerprint>` enthält die **bytegleiche**
`session.json`, einzelne `recording-<fingerprint>`-Pakete und zuletzt
`session-export.json`. Der Fingerprint bindet Rosterbytes, sortierte erwartete IDs
mit ihren Teilnehmerfingerprints beziehungsweise fehlendem Bestand sowie zusätzliche
IDs. Jeder Teilnehmermarker ist mit Pfad, Größe und SHA256 im Sitzungsmarker gebunden;
die vollständigen Quellberichte und Rohmetadatenbeschreibungen bleiben in den
Teilnehmerpaketen. Vollständige UUIDs unterscheiden auch identische Anzeigenamen.

Status je erwartetem Teilnehmer: `missing` bei fehlendem Verzeichnis, `empty` bei
prüfbaren Metadaten ohne bestätigte exportierbare Medien, `partial` bei Medien ohne
vollständigen geprüften Quellabschluss und `complete` bei vollständiger Quelle.
Leere Bestände liefern ihre bekannten Metadaten als eigenes Paket; fehlende Bestände
erzeugen keinen Quellnamensraum. Ungültige Pflichtmetadaten/Identitäten oder
widersprechende bekannte Raum-IDs brechen den Export ab und bleiben erhalten.
Bekannte ungültige Zusatzdaten eines prüfbaren Bestands bleiben wie beim
Teilnehmerexport bytegenau als ungültige Fehlernachweise erhalten.

Zusätzliche kanonische Teilnehmer-IDs werden separat genannt und nicht exportiert.
`sourceComplete` verlangt alle erwarteten Teilnehmer mit vollständiger Quelle und
keine zusätzlichen IDs. Dies ist ausschließlich der belegte lokale Bestand: kein
kryptografischer Mitgliedschafts-, Empfangs- oder Sicherungsnachweis. Änderungen
am Roster, an der Teilnehmervollständigkeit oder später eingegangene fehlende
Teilnehmer erzeugen einen neuen Snapshot; frühere Pakete bleiben erhalten.

Vor dem Sitzungsabschluss werden Rosterbytes, ID-Inventar, alle erwarteten
Quellfingerprints und **alle** Medien, Rohkopien, Untertimelines und Teilnehmermarker
erneut geprüft. Ein früherer Teilnehmer-/Sitzungsmarker allein gilt nicht als
aktueller Integritätsbeleg. Veröffentlichung ohne Ersetzen, Sync und begrenztes
Zurücklesen verwenden die vorhandenen Dateihelfer. Wiederholung erhält Bytes und
Dateizeiten; Konflikte bleiben erhalten. Abbruch/Prozessende kann Teilpakete und
eigene temporäre Dateien hinterlassen; erneuter Aufruf prüft sie erneut. Ein
später Abbruch nach Beginn des letzten begrenzten Markercommits zählt bei dessen
tatsächlichem Erfolg als abgeschlossen.

Budgets: 64 KiB Roster, 128 rohe Takeeinträge, höchstens 32 vorhandene und 32 erwartete
IDs; höchstens 8 MiB **serialisierte** Quellpläne einschließlich abgeleiteter Clock-Evidenz gemeinsam vor Zielschreibbeginn und
8 MiB je Marker. Das ist kein behauptetes 8-MiB-Prozess-RAM-Limit. Bestehende Grenzen
für Medien/Metadaten, 64-KiB-Hash-/Kopierpuffer und Abbruchprüfungen bleiben erhalten.
Große/langsame/volle/entfernte Ablage und Stromausfall sind weiterhin nicht abgenommen.
Blockierende Betriebssystem-I/O kann Abbruch verzögern; kooperierende Leases sind
keine universelle Garantie gegen fremde Pfad-/Dateimanipulation oder Stromverlust.

`rosterVerified:true` bedeutet frische Byte-/Schema-/ID-Prüfung dieses lokalen Rosters.
`timelineAligned:false`, `uncommittedCopied:false`, `retirementAllowed:false` bleiben
ausdrücklich. Keine gemeinsame Platzierung/Driftkorrektur, kein automatischer
Schnittimport oder Löschen. Teilnehmerpakete enthalten die oben beschriebenen
strukturierten Zusatzdaten in Version 2. Neue Sitzungsmanifeste und ihre Fingerprintdomäne
verwenden jetzt ebenfalls Version 2 (`localtake-session-export-v2`). Der neue Leser
akzeptiert Version 1 ohne `clockEvidence`; alte Sitzungsordner bleiben byte-/zeitgleich
erhalten. Teilnehmermanifeste bleiben Version 2, Audio-/Video-Timelines und Rohroster
unverändert. Neue Snapshotnamen binden weiterhin Rohroster, erwartete Quellfingerprints
und Zusatz-IDs; die Clock-Evidenz wird deterministisch aus diesen gebundenen Quellen
abgeleitet und vom abschließenden Manifesthash geschützt. Originalfreigabebelege und
automatischer Schnittimport bleiben offen.

`clockEvidence` ordnet jedes bestätigte Segment seinem Teilnehmer, Spur-/Medienepoch,
Sequenz und gespeicherten Clock-ID zu. Lokales Intervall ist
`track.localStartMs + mediaUs/1000`; geschätzte Zeit in der gespeicherten Koordinator-Epoche
ist `clock.localMs + clock.offsetMs + (local-clock.localMs)*clock.drift`.
Medienlücken und unterschiedliche lokale Ursprünge bleiben erhalten. Die Clock-Datei
muss nach ID und allen Parametern exakt zur Spurclock passen. Fehlt sie, ist sie ungültig
oder widersprüchlich, bleibt das Segment mit ausdrücklichem Ablehnungsgrund ohne Schätzung.

Begrenzte Projektionspolitik: mindestens drei Samples, Unsicherheit höchstens 50 ms,
Drift von 0,999 bis 1,001 und beide lokalen Intervallenden höchstens 15 Sekunden vom
gespeicherten Clock-Referenzpunkt entfernt. Leere/`offline`-/Steuerzeichen-Epochen,
unbrauchbare lokale/projizierte Bereiche und unsichere Zahlen werden nicht projiziert.
Dies ist ein Extrapolationsfenster, **kein Nachweis des Alters der Messsamples**: das
Archivformat speichert deren letzte Empfangszeit nicht. `sampleFreshnessVerified`,
`inputLatencyCalibrated` und `driftCorrectionApplied` bleiben false. Die gemeldete
Clock-Ungewissheit ist keine nachträglich berechnete Fehlergrenze über das Fenster.

Jeder unterschiedliche gespeicherte Epochenname behält eine eigene Domäne mit IDs,
Segmentzahl und geschätzten Grenzen; keine Brücke nach Koordinatorneustart. Zuordnungs-
und Ablehnungszähler betreffen vorhandene bestätigte Segmente. `allSegmentsMapped`
verlangt mindestens ein Segment und nur Zuordnungen; `singleDomain` zusätzlich genau
eine Domäne. Fehlende Teilnehmer und Quellvollständigkeit bleiben getrennt, auch wenn
alle vorhandenen Segmente zugeordnet sind. Keine Datei wird verschoben, resampelt oder
zeitlich neu kodiert; `timelineAligned:false` bleibt. Eingangs-/Kameralatenz und reale
Synchronität sind weiter unkalibriert.

Clock-Evidenz ist auf 4 MiB serialisiert und 100.000 Zeilen begrenzt, zählt zum gemeinsamen
8-MiB-Planlimit und wird vor Zieldateien berechnet. Der Gesamtmarker bleibt bei 8 MiB.
Diese Grenzen sind kein Prozess-RAM-Limit. Abbruch wird je Segment und um die begrenzte
Serialisierung geprüft; alle vorhandenen Quell-/Rostersperren bleiben bis zur Rückkehr.

In Slint startet „Sitzung mit Roster und Teilnehmern exportieren“ diesen Umfang
über den bestehenden besessenen Dateiauftrag. Eine eigene Liste gültiger gespeicherter
Rosters wählt die Sitzung unabhängig vom einzelnen Teilnehmerbestand; keine automatische
Erstauswahl und keine erfundene Teilnehmer-ID. Vollständige Aufnahme-ID bleibt bei
Umordnung erhalten, verschwindendes/ungültiges Roster und Archivwechsel löschen die
Sitzungsauswahl. Ein reines Roster kann auch bei leerem Teilnehmerkatalog gewählt werden.
Beschädigte Roster bleiben in der Metadatenübersicht sichtbar und sind nicht auswählbar.

`Command::ExportSession` übergibt ausschließlich Aufnahme-ID und Ziel. Der Raumautomat
prüft geöffnetes Archiv, gültigen Rosterkatalog, absolutes Ziel und vollständig
geschlossenen Raum. Ein fälschlich als Teilnehmerauftrag gesendeter Sitzungsumfang
wird abgewiesen. Der Dateibesitzer akzeptiert Sitzungsaufträge nur ohne Teilnehmer-ID
und Einzelaufträge nur mit Teilnehmer-ID. Alle vier Umfänge teilen denselben Auftrag,
Abbruchbesitzer und gespeicherten tatsächlichen Join; Profil/Archiv bleiben bis zum
wirklichen Dateiarbeiterende gebunden. Kein neuer produktiver UI-Timer.

Die Ergebniszusammenfassung entsteht auf dem Dateithread; keine vollständigen
Quellberichte oder Medieninventare gelangen in die UI-Snapshots. Anzeige nennt Medien
und Bytes, erwartete/fehlende/leere/partielle/vollständige Teilnehmer, zusätzliche nicht
exportierte IDs, Metadaten und ungültige Rohbelege. Statuszeilen enthalten vollständige
Teilnehmer-IDs und die ursprünglichen Namen, auch bei gleichen Anzeigenamen.
Zusätzlich nennt sie zugeordnete/nicht zugeordnete Segmente und getrennte Clock-Zeitbasen,
einschließlich null bei reinen Rosters. Die begrenzte Zählerzusammenfassung entsteht auf
dem Dateithread; die Clock-Zeilen gelangen nicht in UI-Snapshots.
Rosters, Metadaten und einzelne Teilnehmerabschlüsse erhöhen nicht den Medienzähler
und bestätigen nicht die ganze Sitzung. Erst der tatsächlich beendete Dateiauftrag
liefert den Erfolgspfad. Ein gültiger Export nur des Rosters darf null Medien nennen,
mit ausdrücklich fehlenden Teilnehmern/Teilbestand. Fehler oder Abbruch entfernen
vorherigen Erfolgspfad und Ergebnisdetails für den neuen Auftrag.

## Live-Audio vor und nach der Aufnahme, 04.11.2026

Der Windows-Raumrecorder besitzt zwischen Takes einen eigenen Live-Mikrofonpfad.
Nur das erste vor dem Raumöffnen ausdrücklich ausgewählte Mikrofon kann ihn
starten; ohne separate Live-Audiofreigabe öffnet er nichts. Ein vorhandener
freigegebener Aufnahmeordner bleibt Voraussetzung für diesen Raumadapter.
Es gibt keinen künstlichen Take, Dateischreiber oder Originalbeleg für Live-Audio.
Der Pfad teilt native Formatprüfung, begrenzte PCM-Konvertierung, QPC-/Sample-
Paketprüfung und den vorhandenen begrenzten Opus-Abzweig mit der Aufnahme.
Positionen stammen aus derselben monotonen Raumzeit; es entsteht keine neue
angewandte Original-Clockkorrektur oder A/V-Synchronitätsbehauptung.

Pause sperrt die Ausgabe sofort über die vorhandene Feedgeneration und fordert
außerhalb einer Aufnahme den tatsächlichen Quellen-/Encoderabschluss an. Eine
an eine Generation gebundene Übergabe verhindert, dass alte Eingabepuffer bei
schnellem Pause/Fortsetzen in die neue Freigabe gelangen. Fortsetzen öffnet das
ausgewählte Mikrofon erst nach dem tatsächlichen Join des Vorgängers erneut.
Während einer Originalaufnahme pausiert weiterhin nur der Liveabzweig; der
Mikrofoneingang und unveränderte Originalwerte bleiben aktiv.

Vor Prepare werden Liveeingang und Opus-Worker signalisiert und tatsächlich
gejoint, bevor der Originaleingang geöffnet wird. Nach vollständigem Takeabschluss
kann derselbe ausdrücklich freigegebene Livepfad neu starten. Der Wechsel hat
eine hörbare Unterbrechung einschließlich Aufnahmevorbereitung und geplantem
Start; ununterbrochene Unterhaltung während dieser Grenzen wird nicht behauptet.
Keine zweite parallele Öffnung desselben Mikrofons, kein dauernder Pollingtimer
und keine neue Abhängigkeit. Geräte-/Zeitstempelfehler stoppen diesen Livepfad
sichtbar; ein Fehler verursacht keinen automatischen Öffnungs-/Retryzyklus.
Erneute Freigabe erfolgt durch Pause/Fortsetzen. Raumwechsel/Fensterende hält
die vorhandenen Profil-/Archiv-/Identitätsbesitzer bis zum tatsächlichen Abbau.
Eine während des Joins geänderte Freigabe wird nach dessen Ende erneut gelesen;
eine inzwischen zurückgezogene Freigabe, Raumende oder geschlossener Befehlskanal
öffnen keinen neuen Eingang. Dieser Zustand wird nach dem Warten aktuell geprüft.

Der WASAPI-Adapter nutzt weiterhin das native Mixformat, Shared Mode und seinen
Ereigniswait. Die vorhandene GetBuffer-/ReleaseBuffer-Paarung bleibt in beiden
Modi erhalten. Nur die Aufnahme übernimmt nach Stop ihren begrenzten Rest in
den WAV-Writer; der Livepfad benötigt keinen Dateidrain. Laut Microsoft stoppt
Stop den Stream, schließt ihn jedoch erst nach Freigabe aller Client-/Service-
Referenzen. Deshalb reicht die Stopanforderung für den Quellenwechsel nicht.
[IAudioClient::Stop](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nf-audioclient-iaudioclient-stop),
[Capturing a Stream](https://learn.microsoft.com/en-us/windows/win32/coreaudio/capturing-a-stream).

Gerätewechsel während eines laufenden Takes, physische Audio-/Sensorabnahme, AEC, Bildschirm,
OS-Suspend-/Rechteentzug und andere Plattformadapter bleiben offen. Die genaue
automatisierte Prüfung dieses Schnitts steht in verification.md.

## Livekamera und Vorschau vor und nach der Aufnahme, 04.11.2026

Der Windows-Raumadapter besitzt zusätzlich einen separaten Livekameramodus ohne
Take oder Originalwriter. Nur die erste bereits ausgewählte Kamera und die vor
Raumöffnung ausdrücklich erteilte Livefreigabe erlauben ihn. Der vorhandene
Raum-/Archivbesitzer bleibt Voraussetzung. Der Kameraeingang verlangt direktes,
progressives NV12 mit 1280×720 bei 30 fps. Ein Gerät ohne genau dieses Format
meldet einen Fehler; es gibt keine andere Kamera, Formatkonvertierung oder
heimliche Änderung des Originalprofils als Fallback. Live bleibt auf höchstens
640×360/15 fps und 750 kbit/s Zielbitrate begrenzt, die zugeordnete Vorschau auf
320×180/5 fps. Die Vorschau hält höchstens einen ersetzbaren Bildpuffer.

Pause zwischen Takes beendet Quelle, Encoder und zugeordnete Vorschau. Schnelles
Pause/Fortsetzen bindet Eingangsbilder und Vorschau an die konkrete Freigaberevision;
alte Konvertierungen dürfen nicht nachträglich sichtbar werden. Während einer
Originalaufnahme läuft die bestehende unabhängige Aufnahmevorschau auch bei
Livepause weiter. Vorschau allein ohne Livekamerafreigabe ist mit eigener ausdrücklicher Option
im folgenden Abschnitt ergänzt.

Prepare signalisiert Audio und Video vor dem Warten; beide Liveeingänge und
Encoder müssen tatsächlich beendet sein, bevor die Originalquellen öffnen.
Nach Takeabschluss kann der weiter freigegebene Liveeingang neu starten. Die
Liveausgabe und Vorschau sind an Vorbereitung, geplantem Start und Abschluss
unterbrochen; kein nahtloser Wechsel oder harter Abschlusszeitpunkt für blockierende
OS-Aufrufe wird behauptet. Nach Quellen-/Encoderfehler keine automatische
Wiederöffnung; ein erneuter Versuch braucht Pause/Fortsetzen. Nach jedem wartenden
Join werden aktuelle Freigabe, Raumende und Befehlskanal erneut gelesen.

Der vorhandene asynchrone MF-SourceReader-Pfad behält genau eine ausstehende
Leseanforderung, den begrenzten Callbackslot, Quellenzeitstempel und Flush/Shutdown
auf seinem Besitzerthread. Laut Microsoft liefert jeder asynchrone ReadSample-Aufruf
seinen Abschluss im Callback; die app-erzeugte Medienquelle muss Shutdown erhalten.
Diese Plattformverträge sind keine Geräteabnahme.
[Asynchronous Source Reader](https://learn.microsoft.com/en-us/windows/win32/medfound/using-the-source-reader-in-asynchronous-mode),
[IMFMediaSource::Shutdown](https://learn.microsoft.com/en-us/windows/win32/api/mfidl/nf-mfidl-imfmediasource-shutdown).

Automatisierte Nachweise und Prüfgrenzen stehen im aktuellen Kameraabschnitt in
verification.md. Sensor-/Rechte-/Hotplug-/Suspend-/Thermikabnahme,
Gerätewechsel während Takes, Bildschirm und andere Plattformadapter bleiben offen.

## Eigene lokale Vorschau ohne Liveversand, 04.11.2026

Die erste ausgewählte Kamera kann vor/nach einer Aufnahme jetzt mit einer eigenen
lokalen Freigabe angezeigt werden. Die Option ist zunächst aus, gilt nur in dieser
Anwendungssitzung und ist unabhängig von der getrennten Livefreigabe. Der Callback
prüft die tatsächlich vorhandene Kameraauswahl. Es wird keine Standardkamera gewählt,
keine Quelle vor dem Raum-/Archivbesitzer geöffnet und ohne Livefreigabe weder
Liveencoder noch sendende Kamerafähigkeit im RTC-Mesh eingerichtet. Die bestehende
Vorschaupause schließt zwischen Takes einen reinen lokalen Eingang tatsächlich.

Direktes natives NV12 720p30 und bestehende Grenzen von 320×180/5 fps bleiben.
Wenn lokale Vorschau und Live gewünscht sind, teilen sie einen Kameraeingang.
Ein Wechsel der Freigaben oder Vorschaupause beendet zwischen Takes erst den
alten Eingang und gegebenenfalls Liveencoder tatsächlich und öffnet dann die
neue Kombination. Das unterbricht die Ansicht und gegebenenfalls Liveausgabe;
ein nahtloser Umschaltpfad wird nicht behauptet. Während eines Takes bleibt die
Originalquelle unverändert; lokale Vorschaupause und Livepause betreffen ihre
jeweiligen Abzweige. Nach Prepare-/Takegrenzen gilt der bisherige Join-Vertrag.

Vorschauoption und Pause besitzen eigene Generationen. Späte Konvertierungen,
alte Frames und Fehler dürfen nach Entzug/Fortsetzen nicht wieder auftauchen.
Ein Signal kündigt nur geänderte Eingangsabsicht an; Bildbenachrichtigungen wecken
keine Eingangswiederöffnung. Lokale Quellenfehler sind ohne Live in der Vorschau
sichtbar, ohne automatische Wiederholschleife. Ein defekter Liveencoder wird
beendet, während eine unabhängig freigegebene lokale Ansicht weiterlaufen kann.
Nach wartenden Joins werden beide aktuellen Freigaben sowie Raum-/Kanalschluss
neu gelesen. Raumwechsel/Fensterende hält die bestehenden Besitzer bis zum Ende.

Die lokale Option gilt für die erste ausdrücklich ausgewählte Kamera dieser
Anwendungssitzung. Quellenwechsel erfordert weiterhin Raumtrennung und neue
Quellenauswahl; die sichtbare Vorschauoption bleibt eine Sitzungseinstellung.
Physische Geräte-/Format-/Rechte-/Hotplug-/Suspend-/Thermikabnahme bleibt offen.
Aktuelle synthetische Belege stehen in verification.md.

## Funktionsinventar und Abnahme

Windows enthält den ersten funktionierenden Steuerungsumfang. Die drei anderen
Plattformadapter sind noch offen. Web-Referenz bedeutet vorhandener Code mit den
gesondert dokumentierten Prüfgrenzen; kein neuer vollständiger Hardwarebeleg.

| Funktion und vorhandene Web-Referenz                                                       | Windows                                                                                                                                                                                                                          | macOS | Android | iOS   | Erforderlicher gemeinsamer Nachweis                                                                                                                                                                    |
| ------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----- | ------- | ----- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Raum erstellen/beitreten/einladen, Identität: room/client.ts, session-link.ts, recovery.ts | Steuerung umgesetzt/geprüft                                                                                                                                                                                                      | offen | offen   | offen | Bestehender Koordinator, persistierte Identität vor Netzbeitritt, konkurrierender Start sicher abgewehrt                                                                                               |
| Gerätewahl/Wechsel, mehrere Quellen, Mute: capture/manager.ts                              | Geräteübersicht, explizite Mehrquellenfreigabe, NV12-/WASAPI-Raumpfad implementiert/kompiliert; Sensorabnahme, laufender Wechsel/Mute offen                                                                                      | offen | offen   | offen | Eindeutige Originalspur je Quelle; Quellenfehler isoliert, gesunde Spuren weiter aktiv                                                                                                                 |
| Lokale Vorschau: capture/manager.ts                                                        | Erste freigegebene Kamera während Aufnahme, zusätzlich vor/nach Take mit eigener lokaler Freigabe oder Livefreigabe; begrenzte pausierbare Vorschau, Sensorabnahme offen                                                                                                            | offen | offen   | offen | Dieselbe Capturequelle; begrenzte Bild-/UI-Queues und Löschen bei Stop/Quellenende                                                                                                                     |
| Live-Audio/-Video, Pause und Sparsam: live/mesh.ts                                         | Opus/H.264 vor/während/nach Take mit ausdrücklicher Freigabe; getrennte Pause, tatsächlicher Eingangsjoin zwischen Takes, Empfang und begrenzte Ausgabeplanung implementiert; physische Synchronität/Bildschirm/Hardware offen             | offen | offen   | offen | Gemischter Web-/Native-Mesh mit 2–4 Teilnehmern, NAT und TURN; Originalprofil unverändert                                                                                                              |
| Bildschirmfreigabe: capture/manager.ts, live/mesh.ts                                       | WGC/UI/Vorschau, Screen-Originalspur/Kadenz, Quelle/Consent/Recorder und Session-Join vor Dispatcher-Shutdown geprüft; Vorschauübergabe und typisierte UI-Quellenwahl geprüft; FP16-SDR-Aufnahme mit Prüfung je verwendetem Bild angebunden; separater RTC-Sendeslot und nativer SDR-Live-Produzent mit eigener Freigabe angebunden; statischer Live/Original-Besitzerwechsel geprüft; separater Screen-Empfang/Dekoder/Slint-Ansicht angebunden und an Komponenten geprüft; zwei normale native Actors mit drei Medienrollen/Original/Stop/Wechsel/Reconnect geprüft; gemeinsame Slint-Control-Eingabe und normaler aktiver Abschluss geprüft; Web-/Native-Live in beiden SDP-Rollen mit Wechsel/Neuaufbau geprüft (Web→Native diagnostisch monochrom); gemischte Screen-Originale/Teiltransfer/Export in beiden Hostrollen mit Neuaufbau geprüft; persistierte Mischbestände nach geordnetem und hartem Neustart von Browser und nativen Actorprozessen geprüft; Web-Raumzugang vor Verbindung in strict-IndexedDB gesichert; Webabbruch laufender Dreiquellenaufnahme in beiden Rollen mit ehrlichem Teilbestand und stabilem Export geprüft; nativer Abbruch laufender Dreiquellenaufnahme in beiden Rollen mit regulärem Identitäts-/Archiv-Resume, korrektem partial/done-Status und stabilem Export geprüft; native MediaSynced-/MediaPublished-Prozessabbrüche mit expliziter Archiv-Reparatur und Teiltransfer/Export geprüft; normaler Offline-Reparaturbefehl und Slint-Auswahl/Teilstatus mit Wiederholung/Export/Archivwahl-Rückkehr geprüft; weitere Schreibgrenzen, Unterbrechung während UI-Arbeit, externe Maus/Systempicker und physische Abnahme offen                                                                                                                                                                                     | offen | offen   | offen | Systempicker, OS-Versionsgrenzen, ausdrücklicher Stop und Ressourcenfreigabe                                                                                                                           |
| Chat/Raumzustand: room/client.ts, studio/StudioView.vue                                    | umgesetzt/geprüft                                                                                                                                                                                                                | offen | offen   | offen | Nachrichten und Zustandsänderungen in beiden Richtungen mit Webpartner                                                                                                                                 |
| Host-Qualität, Prepare/Start/Stop, Uhr: core/runtime.ts, clock.ts                          | Qualitätswahl/Raumzeit und Raum-/Recorderactor über echte WSS geprüft; Vorbereiten/Stop und Kamera-Freigabe in Slint; Sensorabnahme offen                                                                                        | offen | offen   | offen | Idempotente Befehle, Teilnehmerbereitschaft, Take-IDs, Epoch-/Clockwechsel und verlorener Stop                                                                                                         |
| Originale H.264/MP4 und F32/WAV: recorder/session.ts, worker.ts                            | Mehrquellen-Raumadapter→Windows-MFT/WAV synthetisch geprüft; MP4 dekodiert, jeder WAV-Wert geprüft; Sensorabnahme offen                                                                                                          | offen | offen   | offen | Unabhängig dekodierbare Segmente, Zeitbasis, begrenzte Warteschlange, Stop/Drain/Commit, Originalqualität                                                                                              |
| Dauerhafte Ablage und Recovery: storage/store.ts, layout.ts, activity.ts                   | Raumzugang/Lease, Segment-Commits/Recovery, Abschluss und konfigurierte lokale Ablage integriert; Anbieteradapter offen                                                                                                          | offen | offen   | offen | Hashes/Metadaten, exklusive Session, Neustart an Commitgrenzen, keine stille Retention benötigter Originale                                                                                            |
| Direkter Host-Transfer: transfer/manager.ts, sync.ts                                       | Frische MP4-/WAV-Raumaufnahmen in beiden Web-/Native-Rollen über RTC geprüft; Prozessneustart, Zielbeleg, Dateiwiederverwendung und Originalerhalt                                                                               | offen | offen   | offen | SCTP-Chunkvertrag, Wiederholung/Deduplizierung, dauerhafter Empfang vor ACK, Abbruch beider Rollen                                                                                                     |
| Export/erneuter Export: export/exporter.ts                                                 | Audio, begrenzter AVC-MP4-Remux, Teilnehmer-/Sitzungsexport mit Rohmetadaten und strukturierter Clock-/Ereignis-/Abschlussauswertung im Kern/CLI/Slint; gemeinsame Timeline/Originalfreigabe offen                               | offen | offen   | offen | Weitere MP4-Profile, große Ausgaben, Clock-/Aux-Fehler, Markerreparatur und sichere Originalfreigabe                                                                                                   |
| Web-Archivbelege und Dateiprüfung: storage/store.ts, export/exporter.ts                    | Getrennte Metadatenübersicht, explizite Inventarfingerprint-/Dateihashprüfung, Originalabgleich und native unveränderliche Snapshotveröffentlichung im Kern/CLI/Slint; bestehende Katalogaktualisierung/Übernahme/Freigabe offen | offen | offen   | offen | Tatsächliche Web-/Native-Exporte und Webleser, volle UI-Identitäten/UTC-Pfad, unveränderte Katalogrohbytes, kanonische Fingerprints, Chunk-/Metadatenhashes, Fehlererhalt und sichere Originalfreigabe |
| Mobile Bedienung und native Dialoge: studio/*.vue                                          | Breites/schmales Fenster und tatsächlicher Windows-Ordnerdialog einschließlich Unicode/Abbruch/Neustart geprüft; Medienpicker offen                                                                                              | offen | offen   | offen | Kleine Displays, Touch, Safe Areas, Rechteentzug und erneute Auswahl ohne Identitätswechsel                                                                                                            |
| Hintergrund/Sperre/Prozessende: recovery-matrix.md                                         | Raumactor-Retry/Epochenwechsel/Raumwechsel/Shutdown mit synthetischem Capture geprüft; Fenster/Suspend/Quellen offen                                                                                                             | offen | offen   | offen | Gesicherten Bestand wiederfinden; fehlendes Ende sichtbar, keine unbelegte Hintergrundaufnahmegarantie                                                                                                 |

Der schmale gemeinsame Rust-Kern soll Protokoll, Zustandsautomaten, Uhrabbildung,
Metadaten-/Integritätsvertrag und Transfer-/Exportlogik tragen. OS-Adapter liefern
Capture, Codecs, Datei-/Rechteoperationen und Lifecycle-Ereignisse. Kein universelles
Pluginframework. Der bestehende Rust-Server validiert bereits Wire-Nachrichten in
apps/server/src/protocol.rs; packages/protocol/src/index.ts definiert den Webvertrag.
packages/native-core enthält nun die gemeinsame Raum-/Identitätssteuerung,
HTTP-/WSS-Anbindung, RTC-Lebenszyklus, optionale lokale Segmentablage und einen
typisierten Teil des bestehenden Wire-Vertrags.
apps/native enthält Slint-Oberfläche, Desktop- und Android-Activity-Einstieg. Der vollständige
Medien-/Transfervertrag ist noch nicht vollständig nach Rust übertragen. WebRTC.rs
ist für den RTC-Transport gewählt; MP4-Muxer und F32-WAV-Schreiber sind separat
eingebunden. Windows-H.264-Adapter und gemeinsamer Quellen-/Raumpfad sind
synthetisch geprüft; der reale Kamerapfad ist kompiliert. Sensor-/physische
Audioausgabeabnahme und andere OS-Codecs bleiben offen. WSS allein ist keine Live- oder
Originaltransfer-Parität; Medien bleiben direkt zwischen Teilnehmern.

## Vorhandene Buildmöglichkeiten und nächster Umsetzungsschritt

| Ziel          | Belegter Stand (Datierung der Einzelprüfungen in verification.md)                                                                                              | Build / automatischer Test / echtes Gerät                                                                                                                                                                                             |
| ------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Windows x64   | ENVY: Rust 1.99.1, MSVC; RTC/originals, Geräte-Metadaten, Raumzeit; MFT-Recorder, Aufnahmevorschau, H.264-/Opus-Livepfade, Geräteersatz zwischen Takes und begrenzte Empfangsplanung | Automatische Kern-/Anwendungs-/Server-, Quellen-/Raum-/Transferprüfungen und Slint mit synthetischen Quellen; aktuelle Einzelstände in verification.md. Sensor-/Ausgabeabnahme, Bildschirm und Wechsel während Takes offen |
| Android ARM64 | Rust 1.99.1, SDK 36/Build-Tools 36.0.0, Java 25, NDK 30.0.16248370; gemeinsamer Slint-Client als cdylib und lokale Debug-APK gebaut | API36-AVD/ARM64-Übersetzung: Raumidentität/Lifecycle, Touch/Insets, explizites Liveaudio mit Fokus, interne Ablage/SAF-Exportsicherung, Audioinventar und flüchtige Ausgangswahl mit Prüfung gemeldeter Routen; Einzelstände und Medienfehler in verification.md. Kamera/Bildschirm, direkter SAF-Archiv-/Importadapter, physisches Routing/Hotplug, vollständiges Handy-Layout und Geräte-/Suspendabnahme offen. [Paketweg und Grenzen](android-native.md) |
| macOS         | Kein Apple-Buildzugang mit SDK in dieser Arbeit bestätigt                                                                                                      | Jeweils offen; nicht als Windows-Crossbuild ausgeben                                                                                                                                                                                  |
| iOS           | Kein Xcode-/Simulator-/Geräte-/Signierungszugang bestätigt                                                                                                     | Jeweils offen; Simulator und physisches Gerät getrennt führen                                                                                                                                                                         |

Die gelesenen Dock-/Feather-AgentManager-Fähigkeitsprofile melden allgemeine
Codex-Arbeit, keinen bestätigten Apple-Builddienst. Das ist keine Aussage, dass
der Nutzer keinen Mac besitzt. Fehlender Apple-Zugang blockiert nur die betroffene
Plattformprüfung, nicht gemeinsame Implementierung oder Windows/Android.

Der Android-Einstieg samt appinternem Profil, Activity-/Fenstergate, gemeinsamem
Raumactor, getrennter TLS-Vertrauenswahl und lokalem APK-Paketweg ist im
[Android-Vertrag](android-native.md) beschrieben. Offene Android-Zellen der
Paritätsmatrix bezeichnen weiterhin fehlende Nachweise auf dem Zielsystem; ein
kompilierter gemeinsamer Pfad ersetzt sie nicht.

### Geräteersatz im geöffneten Raum, 04.11.2026

Bereits gewählte Kameras/Mikrofone lassen sich über die zuvor gelesene Geräteliste
gezielt durch ein Gerät derselben Art ersetzen. Hinzufügen, Entfernen und eine
neue Geräteabfrage erfordern weiter Raumtrennung. Anzahl/Reihenfolge/Arten der
Quellen bleiben im Raum fest; doppelte Geräte, falsche Art und ungültige IDs
werden abgewiesen. Die Auswahl ist flüchtig; IDs bleiben im lokalen Besitzer,
Metadaten verwenden weiterhin generische Kamera-/Mikrofonlabels.

Eine Quellenplanmeldung hält nur die jeweils letzte Wahl. Zwischen Takes werden
Audio-/Videoveröffentlichung und alle alten Produzenten vor beiden tatsächlichen
Joins gestoppt. Erst danach werden die aktuelle Wahl und Shutdown/Kanalschluss
erneut gelesen. Auch ein abgebrochenes Warten behält die echten Besitzer bis zu
ihrem Ende. Vor einer Öffnung wird geprüft, dass der aktuelle Quellenplan noch
gilt; während eines wartenden Abbaus geänderte Auswahl darf keine veraltete Quelle
erneut öffnen. Alte Livepublikationen werden durch ihre bestehenden Stop-/
Generationswachen gesperrt; keine zusätzliche Geräteinstanz oder Queue.

Bei Annahme des Prepare-Befehls wird ein unveränderlicher Quellenplan für diesen
Take gebunden. Auswahl während Vorbereitung/Aufnahme gilt danach. Der aktive
Take behält seine tatsächlichen Quellen, Qualitätsprofile, IDs und Writer; es
wird keine neue Epoche in eine laufende Spur eingefügt. Nach Abschluss verwenden
Live/Vorschau und die nächste Vorbereitung die letzte Wahl. Auch nach Prepare
werden die zwischen Takes verwendeten Factorybesitzer auf den gebundenen Plan
gesetzt, damit die Rückkehr nach Takeende kein altes Gerät öffnet. Livefreigaben,
Originalmasken, RTC-Fähigkeiten und Raum-/Teilnehmeridentität bleiben erhalten.
Jeder Wechsel zwischen Takes unterbricht Live/Vorschau. Kein nahtloser Wechsel,
keine automatische Ausweichquelle bei Geräte-/Formatfehlern und kein Wechsel
während einer laufenden Originalspur. Neue Hardware-/Format-/Rechteabnahme offen.

Ein ausdrücklicher Geräteersatz oder das erneute Bestätigen desselben Geräts
erlaubt nach diesen tatsächlichen Joins einen neuen Vorbereitungsversuch, auch
wenn ein voriger Quellenfehler die Bereitschaft gesperrt hatte. Voriger Take,
Fehler-/Teilstatus, IDs und Dateien bleiben erhalten. Dies ist keine automatische
Wiederaufnahme und keine vorab bestätigte Format-/Speichergesundheit; Prepare
prüft die realen Eingänge und Ablage erneut. Die Warteprüfung setzt die
Bereitschaft bei Shutdown oder geschlossenem Befehlskanal nicht wieder frei.

### Originalspuren maskieren, 04.11.2026

Die Slint-Oberfläche kann alle ausdrücklich gewählten Originalmikrofone durch
F32-Stille und alle Originalkameras durch NV12-Schwarz ersetzen, auch während
eines Takes. Zwei getrennte, zunächst inaktive Einstellungen gelten für diese
Anwendungssitzung und für spätere Takes mit denselben Quellen. Entfernen der
letzten Quelle dieser Art setzt deren Maske zurück. Der tatsächliche Besitzer
entscheidet auch bei verspätetem UI-Snapshot und während Busy/Offline.

Dies steuert ausschließlich die Originaleingänge. Liveversand und lokale
Vorschau verwenden weiterhin die ursprünglichen Daten; Geräte bleiben geöffnet.
Die Oberfläche nennt diese Grenze ausdrücklich. Bereits geprüfte/übergebene,
gepufferte und gespeicherte Daten werden nicht rückwirkend geändert. Ein beim
Umschalten bereits laufender Eingabeaufruf kann noch mit dem vorher gelesenen
Zustand enden. Ab der folgenden Maskenprüfung wird ersetzt; Zeitstempel,
Samplefolge, Auflösung und Qualitätsprofil bleiben erhalten.

Die Eingabe wird vor dem Ersetzen vollständig geprüft. Stille/Schwarz repariert
keinen Ausfall, Zeitbruch, ungültigen Wert oder Pufferüberlauf. Audioblöcke dürfen
weiter innerhalb derselben Grenzen zusammengefasst werden; die bereits maskierten
Werte bleiben erhalten. Keine zusätzliche Queue, Quelle, Konvertierung, Timer
oder Livefreigabe. Eine einmal gebundene Maske kann nicht durch eine fremde
Bindung ersetzt werden. Beim bestätigten Abschluss bleibt je Spur die Anzahl
maskierter zugelassener Audio-Sampleframes bzw. Kamerabilder als Warnung in
`completion.json`; sie zählt Eingaben einschließlich möglichem Vorlauf, keine
separat bestätigte gespeicherte Maskendauer. Einzelne Umschaltzeitpunkte sind
noch kein persistierter Ereignisverlauf. Normale Hash-/Abdeckungs-/Transfer- und
Wiederaufnahmekontrollen gelten für die tatsächlich erzeugten Medien.

Nächster konkreter Schnitt: native Plattform-/Lifecycleadapter weiterführen und Geräteersatz physisch abnehmen;
vorhandene Aufnahme-/Stop-/Abbauverträge erhalten und lokale Vorschau,
Live-Transport sowie Originalaufnahme weiterhin getrennt prüfen.
Den Windows-Sensorpfad nach ausdrücklicher Freigabe physisch abnehmen.
Echte Quellen nur nach ausdrücklicher Auswahl/Freigabe; synthetische Tests weiter
von Sensorabnahme trennen. Vorschau, normale Fenster-/Rechte-/Suspendpfade und
übrige Plattformbuilds weiterführen. Physische Audio-/Mehrquellenaufnahme,
Wiedergabeabnahme und vollständige Sitzungstimeline bleiben offen. Ohne freigegebene Quelle
bleiben Medienbereitschaft und Prepare-Antwort negativ. Der Client ist keine WebView
und noch kein vollständiges Aufnahmestudio.

Builds auf ENVY mit höchstens zwei Cargo-Jobs beginnen. Pro Plattform erst nach
realem Build ausführbare Befehle und Paketspezifikationen ergänzen. Windows kann
zunächst lokal als EXE, später optional MSIX verpackt werden; Android braucht einen
geprüften APK-Weg; Apple nutzt die jeweiligen Xcode-Projekte. Lokale Entwicklungs-
builds und spätere signierte Verteilung sind getrennt. Keine Store-/TestFlight-
Aktion, bezahltes Konto oder Zertifikatänderung wurde vorgenommen.
[Windows-Paketweg](https://docs.slint.dev/latest/docs/slint/guide/platforms/desktop/windows/packaging/),
[macOS-Paketweg](https://docs.slint.dev/latest/docs/slint/guide/platforms/desktop/macos/packaging/).

## Windows starten und prüfen

Mit Rust ab 1.92, MSVC, Windows SDK, CMake und Ninja. Der Windows-Helfer findet
die CMake-/Ninja-Werkzeuge einer vorhandenen Visual-Studio-Installation und
wählt Ninja für den gebündelten Opus-C-Build; er installiert nichts und setzt
Umgebungsvariablen nur für seinen Prozess. Nach dem erstmaligen Laden der
gesperrten Cargo-Abhängigkeiten laufen Build und Tests offline:

```powershell
pwsh -File scripts/native-build.ps1
pwsh -File scripts/native-build.ps1 -Action Test
./target/debug/localtake-native.exe
```

Serveradresse und Namen in der Oberfläche eintragen; für die bestehende lokale
Webentwicklung ist dies üblicherweise http://localhost:43171. Es gibt keine
automatische Verbindung und keinen Gerätezugriff beim Start. HTTPS ist für
entfernte Server erforderlich, HTTP nur für Loopback zugelassen. Der Server muss
denselben öffentlichen Origin für API/WebSocket erwarten. Weiterleitungen von
Zugangs-POSTs werden nicht verfolgt; TLS-Prüfung und vorhandene Systemwurzeln
bleiben aktiv.

Standardprofil unter Windows: %LOCALAPPDATA%/LocalTake/native/profiles/default.
Ein eigenes privates Profil kann mit --data-dir angegeben werden. Raumzugänge
sind sensible Daten: vollständige JSON-Datei schreiben/flushen, ohne Überschreiben
veröffentlichen und zurücklesen, bevor der WebSocket geöffnet wird. Vorhandene
Credentials werden nicht ersetzt. Ein erneuter Einladungsbeitritt verwendet den
bereits gespeicherten Zugang desselben Origins/Raums; beschädigte Einträge bleiben
erhalten und sichtbar, andere Räume bleiben nutzbar. Prozessabbruch ist geprüft,
plötzlicher Stromausfall und beliebige Dateianbieter sind damit nicht abgenommen.

Eine Profilsperre und gemeinsame native Identitätssperren bleiben während
automatischer Wiederverbindung gehalten. Die gemeinsamen Sperren liegen getrennt
von den Profilen unter %LOCALAPPDATA%/LocalTake/native/locks. Browser-Web-Locks
koordinieren sich damit nicht; keine automatische Migration einer Browseridentität
behauptet. Geänderte Anzeigenamen ersetzen den gespeicherten Raumzugang nicht.
Normale Raumwechsel und Fensterschluss warten kooperativ auf den Abbau alter
Sockets, RTC-Treiber und eigener Kanalworker. Verspätete
HTTP-Antworten können keinen inzwischen abgebrochenen Raum mehr öffnen.

Ressourcen sind begrenzt: 16 Steuerbefehle pro Queue, 100 flüchtige Chatnachrichten,
32 Peers/4 MiB Eingangsnachricht, 512 Raumzugänge und 32 KiB je Identitätsdatei.
Ein ausstehender UI-Aufruf reicht auch bei blockierter Oberfläche; er liest den
neuesten Watch-Zustand. Keine permanente UI-Pollschleife. Netzwerkaufbau,
Authentifizierung und stillstehende Verbindung haben Fristen; Wiederverbindung
verwendet denselben gespeicherten Token. Nicht bestätigte Chatnachrichten werden
nicht automatisch nochmals gesendet. Chat ist noch kein dauerhaftes Archiv.

Reproduzierbare Prüfungen, **nacheinander** ausführen, damit Windows kein gerade
laufendes Testbinary beim Neubauen sperrt:

```powershell
pwsh -File scripts/native-build.ps1 -Action Test
cargo test --locked -p localtake-native-core --lib
pwsh -File scripts/native-build.ps1
$env:SLINT_BACKEND = 'winit-software'
./target/debug/examples/ui_smoke.exe work/native-ui
node scripts/native-control-smoke.mjs
```

Der separate kodierte RTC-Versuch wird mit dem tatsächlich verwendeten Rust
1.99.1 und maximal zwei Cargo-Jobs gebaut; Rust 1.92 ist dafür noch nicht real
gebaut worden. Die Windows-Abhängigkeitsmetadaten deklarieren keine höhere
Mindestversion. Zuerst bauen/testen, danach den Prozess-/Browserlauf starten:

```powershell
cargo test --locked -p localtake-native-core --features rtc -p localtake-server
cargo build --locked -p localtake-native-core --features rtc --example rtc_probe
cargo build --locked -p localtake-server
node scripts/native-rtc-smoke.mjs
```

Der letzte Befehl startet ausschließlich einen eigenen lokalen Koordinator und
Vite, einen Rust-Probetreiber und isolierte Desktop-Edge-Profile. Die normale
Vue-LiveMesh spricht über den Koordinator mit dem Rust-Transport; eine Node-
Testfixture übernimmt dabei Authentifizierung/Signalweiterleitung und wählt
synthetische Offerer-IDs mit dem frischen eigenen HMAC-Schlüssel. Kein öffentlicher
Koordinator, keine echten Einladungen/Nachrichten oder Nutzerprofile. Probetreiber
und HTML-Testplayer zeichnen nichts auf. Die Quellen sind ein WebAudio-Oszillator
mit 660 Hz, die Browser-Fake-Kamera und eine generierte 320×200-Canvas-Spur.
Signalisierung bleibt Loopback; Medien-UDP wird an lokale Netzwerkschnittstellen
gebunden, ohne öffentliche STUN-/TURN-Dienste oder Änderung von Firewallregeln.

Vier Fälle werden geprüft: VP8/H.264 jeweils mit Rust oder Web als Offerer,
Opus-Audio und zwei getrennte Videoslots mit korrekten 48-/90-kHz-Takten und
Browserdekodierung nach Rust-Rückspiegelung. Unterschiedliche Bildformate
erkennen vertauschte Kamera-/Bildschirmspuren. Je Fall empfängt das Web zwei
Kontrolltexte und 64 Binärnachrichten à 16 KiB (1 MiB); SHA-256 und Reihenfolge
der beiden erzeugten Nachrichtenfolgen müssen stimmen. Geordnetes Schließen
wartet auf eigene Tasks/Treiber und das Entfernen des Remotes im Web.

Der vollständige Vierfalllauf bestand mit Edge 156.0.4314.58 ohne unbehandelte
Browserausnahmen oder CSP-Verstöße. Quellfingerabdruck **3b453baee57a…** für
rtc.rs, rtc_probe.rs und native-rtc-smoke.mjs. 15 Kerntests einschließlich sechs
RTC-Regressionen, 17 Servertests, erneuter normaler Slint-Windows-Build ohne
RTC-Feature und die vollständige Formatprüfung bestanden. Alle eigenen
Testprozesse wurden anschließend beendet.

Die gemischte Probe hat drei konkrete Anpassungen erzwungen: leeren MID-
Platzhalter der Bibliotheks-ICE-JSON weglassen; Medien anhand der SDP-MIDs und
festgehaltener Slotobjekte zuordnen; beim Antworten fehlende Sender mittels
`add_track` in den vorhandenen Transceivern anlegen und deren Wiederverwendung
prüfen. Der erste Test mit reinem Loopback-Mediensocket scheiterte am lokalen
Windows-UDP-Routing (separat ENETUNREACH/EADDRNOTAVAIL nachgewiesen). Ein Test-
Raumname und ein wartender Player mussten ebenfalls in der Fixture korrigiert
werden. Eine zufällige UUID-Auswahl für die Offerrolle war nicht zuverlässig;
die Testidentitäten sind jetzt deterministisch. Diese früheren Versuche sind
keine bestandenen Mediennachweise.

Die Probe bestätigt kodierten RTP-/SCTP-Transport. Sie bestätigt keine native
Capture-/Codec-/Wiedergabeanbindung, keinen kompletten Transfer-/ACK-Vertrag,
Originalablage oder Export. Auch gemischte Netze, erzwungenes TURN, laufende
Medien nach Reconnect, andere Plattformbuilds und echte Geräte bleiben offen.
Der damalige Integrationsschnitt band `rtc` an Raumautomat und Slint-Client.
Seine Medien-/Archivbereitschaft blieb wegen fehlender OS-/Ablageadapter falsch;
der aktuelle Originaltransfer ist oben beschrieben.

Vor der RTC-Integration bestand der Kern-/Vue-Lauf mit Desktop Edge 156.0.4314.58:
beide Rollen, Chat beidseitig, Host-Qualität, korrekt gemeldete fehlende Medien-/Archivbereitschaft,
zweite Instanz und kopierter Zugang abgewehrt, harter nativer Prozessstopp mit
hashidentischen Credentials, echter Koordinator-Prozesswechsel und wiederholter
Einladungsbeitritt ohne neue Gastidentität. Quellfingerabdruck 1d879470523b…
(Rust-/Slint-Quellen des Clients/Kerns). Ein erster Test erwartete nach Disconnect
einen unverbundenen Peer; der Koordinator entfernt berechtigt einen Peer ohne
Aufnahmen. Die korrigierte Prüfung akzeptiert dessen Abwesenheit.

Zusätzlich wurde die damalige Windows-EXE mit isoliertem Profil über ihre tatsächliche
Oberfläche bedient: Raum erstellt, echter Vue-Gast beigetreten, Chat in beiden
Richtungen sichtbar, Dropdown-Qualität 720p im Web bestätigt, AboutSlint über das
Hilfe-Menü geöffnet und Anwendung ordentlich geschlossen. Keine echten Geräte
geöffnet. Der automatische UI-Lauf prüfte außerdem sieben Callbackbindungen,
ungültige Chatentwürfe, Winit-/Software-Rendering bei 860×900 und 390×915 sowie
den Über-Dialog. Ein zunächst seitlich abgeschnittener schmaler Aufbau wurde
korrigiert und erneut angesehen. Das schmälere Desktopfenster ersetzt keinen
Android-/iOS-Test. Keine Releasepakete oder Plattformsignierung gebaut.

Der neue Integrationslauf verwendet `room_probe --features rtc` und den aktuellen
Vue-Client. Rust übernimmt dabei selbst HTTP, Authentifizierung und Signalisierung.
Neben normalen Host-/Gastzugängen werden zwei synthetische gespeicherte Zugänge
mit dem frischen Schlüssel des eigenen Testkoordinators vorbereitet, um beide
SDP-Rollen sicher abzudecken. Ein geschlossener Datenkanal muss mit neuer Link-ID
und derselben Socket-connectionId wiederkehren; ein verspäteter alter Restart
darf den neuen Link nicht ersetzen. Originalangebote erhalten nur eine Ablehnung.
Der abschließende Integrationslauf bestand mit Edge 156.0.4314.58, ohne
unbehandelte Browserausnahmen/CSP-Verstöße und mit null verbliebenen eigenen
Testprozessen. Fingerabdruck der Rust-/Slint-Client-/Kernquellen **eb009bba668b…**.
23 Kerntests mit RTC, 17 Servertests, Windows-Clientbuild mit aktiviertem RTC
und die vollständige Formatprüfung bestanden. Der Kern ohne RTC bestand mit
zehn Tests. Nach Einbau der Task-Erfassung bestand auch die separate Medienprobe
erneut vollständig: beide SDP-Rollen für VP8/H.264, Opus, korrekte getrennte
Videoslots, je 1 MiB geordnete/Hash-geprüfte SCTP-Testnachrichten und sauberer
Abschluss in allen vier Fällen. Keine neuen Plattform-/Hardwarebelege.
Keine Node-WebSocket-Weiterleitung in diesem Integrationslauf. Der separate
kodierte Medienversuch verwendet weiterhin seine ausdrücklich beschriebene
Testweiterleitung und RTP-Rückspiegelung.

Die zusätzliche manuelle Fenster-Schließprüfung für den integrierten RTC-Stand
blieb offen: Computer Use meldete `Trusted RPC service is not configured: sky`.
Der automatisierte Shutdown des tatsächlichen Raumautomaten mit noch lebendem
UI-Befehlssender ist geprüft; daraus wird kein erneut bedienter normaler
Fensterschluss abgeleitet. Keine Kamera-/Mikrofonrechte oder Systemeinstellungen
geändert.


2026-11-08 / TASK-0155 turn156: export actual interrupted Android fixture prefixes on Windows.
The real Archive::export_recording / recording_export CLI now has a bounded
receipt-driven check in scripts/native-aborted-export-check.mjs. It requires a
pinned JSON config (binary, independent parser bundle, active-abort checkpoint,
process-absence receipt and copied-private-files manifest); a fresh work/ directory
prevents blind replay. It copies only synthetic archives into new mirrors and
preserves every captured input. It creates durable intents for first/repeat CLI
invocations; no emulator, product, UI, server or sensor is started.

Two genuine interrupted-source cases from turn155 pass, each through first export
and a second CLI process to the same target:
- c4ea1634-7a80-4c93-a2b1-54aa7423b7cb / recording26a05660-4e9a-4645-85e0-062d86065fe9:
  source12files327370B, one confirmed20-frame/2s prefix, one uncommitted MP4 plus
  pending journal, no completion. This case had failed G2 before Worker allocation.
- 69089670-bd28-4e5d-8ffd-ec313cda7505 / recording5aab8fc2-8561-49b5-8810-64e93b6b0c04:
  source25files782696B includes the other Saved40-frame take. Only the explicitly
  selected old interrupted recording is exported; the sibling remains untouched.

Each export contains one20-packet AVC MP4/2s, five byte-exact known metadata copies,
video timeline and final recording manifest. All output hashes verified. Independent
pinned Mediabunny1.60.0 compares every encoded packet SHA/size/PTS/duration/key and
AVCC codec/geometry/configuration hash to the corresponding committed source.
No new pixel decode; these original prefixes were independently decoded in155.
No uncommitted media, pending journals, locks, sequence reservations or sibling
metadata is copied as original metadata/media into the package. Two empty export
locks are the exporter's own output locks, not copied source locks.

All37sourcefiles1110066B retain exact bytes, mode bits and mtimeNs, including
uncommitted MP4s and journals. Missing completion stays absent; no recovery,
promotion, completion fabrication, cleanup, retirement or transfer ACK. First/
repeat directory, fingerprint, manifest, every output byte and mtime are identical.
Total20packagefiles417748B:2media+10metadata+2timelines+2manifests+4ownemptylocks.
JSON sourceComplete=false,uncommittedCopied=false,retirementAllowed=false and
sessionMembershipVerified=false despite metadataVerified=true.

One successful current native-core Windows CLI build, offline/locked/jobs2, Rust
1.99.1/dev assertions, original feature only. Executable2694144B and parser1479828B
are copied/hash-pinned, not mutable Cargo target evidence. New JS harness only,
no Rust/product/Clock/queue/codec/lease/segment algorithm change.634source inputs
reconstructed via4small copies; docs appended after the run. Generic suites and
prior Android/process-abort/encoder probes are not repeated. Normal152client and
installed product not rebuilt/installed/started. No current on-device preservation
scan or crash-buffer collection; prior155 device evidence remains prior evidence.
Task-specific process/SDK port checks empty; an unrelated/new Cargo observation
is recorded and left untouched, no global quiet claim. Protected files and old
evidence rehashed. No attachments/uploads/commits/deployment/cache deletion/move.

This verifies the Windows API/CLI handling Android-produced synthetic interrupted
files, not actual Android export/SAF or the Slint UI on this exact source, export
process interruption or power loss. Next exercise the existing actual Slint
recording-export callback/owned file job on a fresh mirror with Missing completion,
uncommitted tail and Saved sibling; verify exact selected IDs, partial summary,
source preservation and real join/lease release. OverallTodo; earlier capture/Clock/
physical Edge/thermal/Apple/mixed-session/platform/Web gaps remain separate.
Evidence work/task155-aborted-export-{verification,check,final-rehash,next-work}.json.


2026-11-08 / TASK-0155 turn157: Slint export of an actual synthetic interrupted archive.
New example apps/native/examples/aborted_export_ui_smoke.rs uses the actual
StudioWindow choose-archive and recording-export callbacks, offline core actor,
and existing owned file operation on a fresh copy of turn155 fixture69089670.
No sensor, product profile, room/peer connection or actual folder picker opens.
Build only this example with cargo build -p localtake-native --example
aborted_export_ui_smoke --offline --locked -j 2. Its private JSON config specifies
the fresh owned work/ root, exact recordingId/participantId/siblingRecordingId,
syntheticOnly=true and expectedManifestPath from the pinned prior CLI result.
The bounded preparation/runner/checker and exact config are saved under
work/task155-aborted-export-ui-*. It never reuses a prior attempt directory.

Current successful UI process invokes export twice. Exact old recording5aab8fc2
and participant2639cf42 are selected explicitly after the placeholder survives UI
events; the separate Saved40 recordingabf5e9a3 remains outside the export. Catalog
completion stays Missing for the old take and SourcesSaved for its sibling. UI
renders a partial participant scope, three notices/unsecured remainders, five
known metadata copies, unfinished media excluded and originals retained. One
20-frame/2s AVC MP4 plus five metadata files, timeline, final manifest and two
own empty export locks:10files208874B. All package hashes/bytes match the turn156
CLI package/fingerprint e4fb15bf7c2ad701c1189d5e28d3c4769e62b00bcdfc33754d4b1ae562793987.
First/repeat output directory, every package byte and mtime are identical.

All25sourcefiles782696B and the captured inputs retain bytes/mode bits/mtimeNs,
including pending journal, uncommitted MP4 and Saved sibling. Completion is not
created; sourceComplete/uncommittedCopied/retirementAllowed/sessionMembershipVerified
remain false while metadataVerified=true. Independent pinned Mediabunny1.60.0
compares20encoded packet hashes/sizes/PTS/durations/key flags and AVCC configuration
against the committed source and prior CLI proof. No new pixel decoding. Completed
state is published by the existing production file owner only after its real join.
The fixture explicitly joins the actual controller thread before saving success;
archive/profile leases are then reacquired and the catalog checked again.

Retained attempts: one preparation path error before source copy/child intent,
and one actual UI process failure when the fixture tried to read Windows' locked
empty archive.lock. The outer60s watchdog ended that own failed process; no join
is claimed for it. Its25sourcefiles and already committed10file export package
are independently verified afterward. The corrected inventory accounts for empty
files by zero length plus metadata while the actor holds its byte-range lock;
after join Node reads the complete inventory, including all lockfiles. A fixture
panic now exits101 promptly. No production lock/export rule was changed.

The initial rustfmt invocation recursively formatted10existing source files.
Each change was reproduced as rustfmt(the immutable original), saved for audit,
and restored byte-exactly before frozen builds. All634prior source contents match.
Three successful example build invocations: initial unfrozen attempt (never run),
a cached build after restoration (used by the failed UI attempt), and current
corrected rebuild (used by the successful UI attempt); zero compiler failures.
635source-input inventory, two small reconstruction copies per frozen snapshot;
no claim that every inventory path is compiled on Windows. Two immutable exe
snapshots preserve failed/current runtime binaries, no mutable target pin.

Task-specific UI/export/SDK process and port observations are empty at completion.
No SDK/device scan or crash buffer this turn; prior155 device/Bluetooth evidence
remains prior. Protected files/old product APK/previous evidence are rehashed.
No generic suites, old camera/Clock/encoder/process-kill probes, normal client or
Android builds/installs, uploads, attachments, commits or cache deletion/move.
This is Windows Slint export of Android-produced synthetic files; actual Android
SAF/export, interruption during export, power loss, sensor admission and wider
platform/physical Edge/thermal/Apple/mixed-session/Web gaps remain open. OverallTodo.
Next: bounded deterministic interruption of an owned recording-export subprocess
after a published output but before its final manifest, then a fresh-process retry
and repeat on this synthetic partial input; preserve source and unfinished target.
Use an observable progress checkpoint, exact own process guard and actual exit,
not a timing guess. No change to production atomicity/lease/capture gates.
Evidence work/task155-aborted-export-ui-{verification,recorded-check,final-rehash,next-work}.json.


2026-11-08 / TASK-0155 turn158: guarded process interruption after real media publication.
New bounded packages/native-core/examples/recording_export_checkpoint.rs pauses
at the actual Archive::export_recording MediaPublished callback. Its originals
feature requirement is registered explicitly in native-core/Cargo.toml; no new
dependency or production export/Clock/queue/lease/codec rule. The fixture requires
a fresh synthetic work/export-abort-<uuid>/source and empty destination, emits a
small fsynced checkpoint plus stdout, and has a30s hold limit that fails rather
than continuing normally. Current source-input inventory636 is reconstructed
with3small copies; it includes paths not compiled on Windows.

One successful current case, fresh copy of captured155 fixture69089670 with old
recording5aab8fc2/participant2639cf42 Missing+pending and Saved40 siblingabf5e9a3.
At checkpoint exactly one published AVC MP4/200839B plus two empty export locks;
no video timeline, copied metadata or final recording manifest yet. Parent
verifies all25sourcefiles782696B and the three-file destination before termination.
The Windows guard checks binary SHA/size/path, exact child/parent PID, CIM creation
text, .NET start ticks and full command line against the original observation,
checkpoint PID/source/destination/IDs/stage/hash, media SHA/size/mtimeNs and absent
final manifest. It terminates only that retained process handle.

PID12956 actually exited; WaitForExit and PID absence plus Node child close prove
exit. Node reports4294967295/signalnull; .NET ExitCode is unavailable/null, not
invented. No normal joins claimed. Source and three published files remain byte/
mode/mtimeNs exact after exit. Two new normal CLI processes retry then repeat.
The pre-kill media and locks retain every byte and mtime; no extra package or
media duplicates. Final10files208874B match all156/157package hashes and manifest
fingerprint e4fb15bf7c2ad701c1189d5e28d3c4769e62b00bcdfc33754d4b1ae562793987.
Whole package remains byte/mtime exact on repeat. Missing completion, pending
journal, uncommitted MP4 and Saved sibling remain unchanged. sourceComplete,
uncommittedCopied,retirementAllowed,sessionMembershipVerified remain false while
metadataVerified=true. Independent pinned Mediabunny1.60.0 verifies20encoded
packet hashes/sizes/PTS/duration/key flags/AVCC versus confirmed source and prior
CLI proof; no new pixel decode. No UI, Android exporter/SAF, sensor or product run.

Two failed guard attempts remain separate, not interruption successes. First
GetFullPath call parsed the -replace operands as method arguments; Observe failed
before host termination. Second guard refused creationTimeUtc because default
PowerShell ConvertFrom-Json converts ISO strings to DateTime. Corrected read uses
-DateKind String and retains exact strict identity comparisons; read-only actual
normalizer/JSON-type/media-nanosecond checks pass. Both old fixture processes
exited101 at their bound without host termination. First final child stdout/
stderr were not retained; checkpoint and exit receipt are retained. Second final
stdout/stderr are retained. All75copied sourcefiles2348088B across the three cases
and the captured input remain unchanged; both failed partial three-file outputs
are independently verified. AllRecordedEvidence/current contracts true; all
attempted scenario contracts false because the two unexpected guard failures
are not reclassified. Original and both corrected guards/configs remain pinned.

One successful current Windows native-core build of normal CLI plus checkpoint
example, offline/locked/jobs2/Rust1.99.1,19.69s. Normal CLI executable2694144B/SHA
1329d6484617057880ac43db647a12583e122cc43a36ebee5b5aadcab094509d is byte-identical
to156; checkpoint2657792B/SHAe626739fe569c93179acc53805e43496f19006f24f497209c5bd6ad4bde67f52.
Both immutable copies, no mutable target pin. No compiler failure. Cargo stderr
retains two cached warnings (server fetch_update deprecation and unused lifecycle
subscribe); no server or generic suites started. Normal client/Android not built
or installed. Final task-specific export/SDK process/port observations empty;
a new unrelated Cargo process is observed and left untouched, no global idle claim.
Protected files and previous evidence rehashed; no SDK/device preservation/crash
buffer scan this turn, prior155 device/Bluetooth evidence remains prior. No
attachments/uploads/commits/deployment/cache deletion/move or foreign stops.

This proves interruption between completed media publication and final manifest,
not kill inside write/fsync/rename or power loss. Next use a fresh case at actual
ManifestSynced, preserving the orphaned temporary final-manifest bytes after kill,
then retry/repeat without promoting that orphan or overwriting earlier files.
Pin the exact orphan inventory separately from final package files; do not delete
it to make a fixed file count pass. Earlier sensor/SourceClock/physical Edge/heat/
Apple/platform/mixed-session/Web gaps remain open; CAPTURE_SUPPORTED=false.
OverallTodo. Evidence work/task155-export-abort-{verification,recorded-check,
supplement,final-rehash,next-work}.json.


2026-11-08 / TASK-0155 turn159: actual ManifestSynced interruption with retained temporary manifest.
The existing recording_export_checkpoint example now selects an explicit real
MediaPublished or ManifestSynced callback (default MediaPublished; sixth argument
ManifestSynced for this run). The same30s bounded hold fails rather than returning
normally. Production original/export/codec/Clock/queue/lease rules and Cargo.lock
are unchanged. Current636source-input inventory frozen before build, reconstructed
with2small copies; not every inventory path is compiled on Windows.

Current successful synthetic case: fresh copy of155 fixture69089670 with old
Missing/pending recording5aab8fc2, participant2639cf42 and Saved40 siblingabf5e9a3.
At the real ManifestSynced callback the exporter has written/synced/hashed its
temporary final manifest and has not published recording-export.json. Parent
observes9published files204376B and one4498B .pending-media-export-* candidate.
Its exact bytes/SHA/parsed body match the prior final manifest, with unchanged
partial/source flags; one captured name only, no broad ignore of arbitrary files.

The guard retains exact binary/PID/parent/creation-text/startticks/commandline/
checkpoint/media checks and additionally hashes the held temporary manifest,
checks its path/size/mtimeNs and expected manifest SHA, then terminates only the
observed process handle. Actual exit/PID absence/Node child close confirmed. No
normal joins claimed. After exit all25sourcefiles782696B,9published outputs and
the candidate retain exact bytes/mode/mtimeNs. Candidate file identity also stays
unchanged. Two new CLI processes retry and repeat: final10file208874B package
exactly matches156/157/158 hashes/fingerprint, plus the same separate4498B orphan.
Destination11files213372B, no extra media/metadata/package duplicates. Whole
destination remains byte/mode/mtime exact on repeat. Stable different NTFS file
IDs prove final manifest and retained orphan are different files; the candidate
is not renamed, adopted or deleted to obtain a fixed ten-file count.

Completion remains Missing; uncommitted MP4, pending journal and Saved sibling
unchanged. sourceComplete/uncommittedCopied/retirementAllowed/sessionMembershipVerified
remain false while metadataVerified=true. Independent pinned Mediabunny1.60.0
compares20encoded AVC packet hashes/sizes/PTS/durations/key flags and AVCC with
the committed source and prior CLI proof; no new pixel decode.

Retained failures: a generated guard failed static parsing before any runtime
config/copy/child because JS replacement-string dollar-apostrophe expanded a
suffix; fixed function replacement, invalid script retained. First actual guard
then refused to hash the writer-held temporary manifest using Get-FileHash's
incompatible default sharing. No host stop occurred; fixture self-exited101 at
its bound. Normal panic unwinding removed that temporary candidate, not an agent
cleanup; its4498B snapshot is retained and all9published files/source remain exact.
Corrected guard opens read-only with ReadWrite|Delete sharing and hashes the full
stream. An actual owned writer/reader check reproduces default denial and proves
the corrected shared reader's SHA, without weakening hash/identity checks.
Two checkpoint processes total, one guarded termination, one failed self exit,
two successful fresh CLI exports; one static failure. AllRecordedEvidence/current
contracts true; allAttemptedScenarioContractsPassed false. No failed root replay.

One successful current core CLI/checkpoint Windows build, offline/locked/jobs2/
Rust1.99.1,19.38s; zero compiler failures,2cachedstderr warnings retained. Normal
CLI2694144B/SHA1329d6484617057880ac43db647a12583e122cc43a36ebee5b5aadcab094509d
identical156. Checkpoint2659328B/SHA152e7163e512e59241e3fa1050731e230340c57a21b0466ac3d2ca6466ece535.
Both immutable snapshots; no mutable target pin. No generic suites or previous
Clock/camera/encoder/abort probes, Slint UI, actual Android export/SAF, sensor,
product, server, normal client or Android builds/installs. Final task-specific
export/SDK processes/ports empty. New Cargo observed and left untouched; no global
idle claim. Protected files, prior evidence and local old product APK rehashed.
No fresh device inventory/crash buffer; prior155 device/Bluetooth evidence stays
prior. No attachments/uploads/commits/deployment/cache deletion/move/foreign stops.

This is Windows interruption after completed manifest write/sync/hash and before
publication; no kill within write/fsync/rename or power-loss guarantee. Next actual
Slint recording-export callback/owned actor on a fresh source+destination copy
containing this verified package and the separately pinned orphan. Require exact
11file inventory and original orphan name/hash/ID scope, preserve it through two UI
exports and actual join/lease release; do not mutate this saved proof. UI must
continue to render participant partial/unsecured scope and avoid false completion.
Wider sensor/SourceClock/physical Edge/thermal/Apple/platform/mixed/Web gaps stay
open; CAPTURE_SUPPORTED=false. OverallTodo. Authoritative runtime config
work/task155-manifest-abort-shared-config.json; evidence work/task155-manifest-abort-
{verification,recorded-check,final-rehash,next-work}.json.


2026-11-08 / TASK-0155 turn160: actual Slint export retains the exact ManifestSynced orphan.
The existing aborted_export_ui_smoke example has an explicit restoredDestination
mode. A fresh copy of159's successful25file782696B source and11file213372B
destination is used; the saved159 proof remains unchanged. Initial exact file
allowlist:10normal208874B package files plus the specifically pinned4498B
.pending-media-export-0VxlAR file. No wildcard exemption, deletion, adoption or
promotion of that orphan. The original empty-destination mode is retained; its
older157 runtime evidence is not presented as a new run.

One actual Windows Slint process invokes the real recording-export callback
twice through the offline core actor and owned file worker. Placeholder remains
unselected until explicit old recording5aab8fc2/participant2639cf42 selection;
Saved40 siblingabf5e9a3 stays separate. UI shows participant partial/unsecured
scope,3warnings or uncommitted remnants,5known metadata files and no retirement
permission. Old source completion stays Missing; pending journal and uncommitted
MP4 remain. sourceComplete/sessionMembershipVerified/uncommittedCopied/
retirementAllowed remain false, metadataVerified=true. One committed20frame/2s
AVC file200839B is included.

Rust compares every source and destination byte, readonly flag and modified time
after each callback. Parent independently reads all files after actual controller
join and compares hashes, bytes, mode bits and nanosecond mtimes to the clone's
own pre-run baseline. NTFS identities of the orphan and final manifest are stable
and different before versus after both callbacks. Original159 source/destination
and their two manifest file IDs also remain unchanged. Copy timestamps are not
assumed equal to original timestamps. Independent pinned Mediabunny1.60.0 checks
20encoded packet hashes/sizes/PTS/durations/key flags and AVCC against source and
156/159 proofs; no new pixel decode. Profile/archive leases are retained while
the actor lives and both are actually reacquired after its real thread join.

One current offline/locked/jobs2 Windows example build with Rust1.99.1,1m26s;
zero compiler errors or warning lines in current logs.636inputs frozen before
build,2reconstruction copies; inventory is a superset, not all paths compile on
Windows. Immutable example58496000B/SHA29b05365b0ea56a9e89437eb9ceda5a695aade09ef2160afb486a533f3e11f8d.
One UI process,2callbacks,exit0; no preparation/build/runtime failure this turn.
Only this example and3documentation appends changed; production Rust/algorithms,
Cargo manifests and lock unchanged. No normal-client/Android build/install, SDK,
sensor, device, product, room, server, peer, network or picker run. Final task
process/SDK/port observations empty; observed unrelated Cargo left untouched. No
global idle claim or fresh device/crash-buffer evidence;155 device/Bluetooth
checks stay prior. Protected files, old product APK and declared prior evidence
checked. No attachments/uploads/commits/deployments/cache cleanup/foreign stops.

This verifies UI re-export of an already published package with a retained orphan.
Next distinct case: actual UI publishes a missing final manifest directly from a
fresh reconstruction of159's recorded pre-publication state (9published normal
files204376B plus the4498B orphan), without a CLI retry first. Copy only the pinned
checkpoint-state files into a fresh destination; do not remove anything from
current evidence. Explicitly report reconstruction rather than a new process
termination. Require exact initial10files208874B, final11files213372B, preserved
nine published files/orphan/source, new separate final file, repeat and actual
join/lease release. Android/SAF, sensor/SourceClock admission, physical Edge/thermal,
Apple/platform/mixed/Web gaps and kill within write/fsync/rename or power loss
remain separate. CAPTURE_SUPPORTED=false. OverallTodo. Evidence:
work/task155-orphan-ui-{verification,recorded-check,final-rehash,next-work}.json.


2026-11-08 / TASK-0155 turn161: actual UI publishes the missing final manifest from recorded checkpoint state.
The same bounded Slint example now has an explicit pendingManifest mode. It
reconstructs159's recorded ManifestSynced state on fresh copies:25sourcefiles
782696B,9published outputs204376B and the named4498B orphan, with no final
recording-export.json. Exact initial10file208874B allowlist matches159 checkpoint
pins, including hashes/modes/mtimeNs at origin. The subset is copied; no file is
removed from159/160 evidence. This is reconstruction, not a new process kill.

Without a CLI retry, the first real StudioWindow recording-export callback goes
through the offline actor/owned file worker and creates only the missing4498B
final manifest. Initial nine files, orphan and whole source remain unchanged.
Before the second callback, fixture writes/syncs a first-result receipt and
waits in its bounded event loop. Parent independently reads all11destination
files213372B, checks hashes/bytes/mode/mtimeNs and different final/orphan NTFS IDs,
then atomically publishes the acknowledgement. Only then does the fixture invoke
the real second callback. Entire destination, including both file identities,
remains identical to that first observation. Source checked inside Rust after
each callback; parent reads the complete source after actual actor join to avoid
reading its held archive byte-range lock. Archive/profile are actually reopened.

Explicit old recording5aab8fc2/participant2639cf42 selection, initially blank
placeholder and separate Saved40 siblingabf5e9a3 are checked. UI remains a
participant partial export with3warnings/uncommitted remnants and5known metadata
files. Source stays Missing; pending/uncommitted media retained. Manifest flags
sourceComplete/sessionMembershipVerified/uncommittedCopied/retirementAllowed are
false, metadataVerified=true. Normal10file208874B package matches156/159 exactly.
Independent pinned Mediabunny1.60.0 checks20AVC packets and AVCC against source
and earlier proof; no new pixel decode. Origin159 source/destination and both
manifest IDs,160 proof and protected files remain unchanged.

One Windows example build, offline/locked/jobs2/Rust1.99.1,1m16s; no current
compiler errors or warnings.636inputs frozen beforehand with2reconstruction
copies; inventory is a superset, not every path compiles on Windows. Immutable
example58542080B/SHAdb4d238ac10ceca14cb449dc710cac25d91b2e1531c2a70f0f1c8aed093e6e3b.
One UI process/two callbacks/exit0, no build/preparation/UI/observer failure. An
initial orchestration-JS syntax error occurred before any nested tool/action and
is recorded separately. Only this example and3documentation appends changed.
Production Rust/Cargo/lock and policies unchanged; old empty/existing-final UI
modes not rerun. No normal-client/Android build/install, SDK/device/sensor, room,
server, peer, network or picker run. Final task processes/SDK ports empty; no
global idle claim, cache cleanup, foreign stops, uploads, attachments or commits.
No fresh on-device inventory/crash scan;155 device/Bluetooth evidence stays prior.

Next use the existing Android document ZIP path (ExportZip/DocumentExport and
provider harness) with this synthetic partial11file package. First establish its
Java ZIP compatibility and exact contents/source preservation, then an isolated
owned-emulator document-provider copy/readback/resume. A confirmed ZIP is a backup
receipt, not proof of complete media/session coverage: retain the manifest's
partial flags and explicitly account for the extra orphan, without deletion or
media promotion. Reuse existing budgets/guards and obtain fresh device-preservation
/crash baselines before any Android run; never update/start the old product. No
Android/SAF verification of this exact case yet. Direct SAF archives, actual
sensors/SourceClock admission, physical Edge/thermal, Apple/platform/mixed/Web and
kill within write/fsync/rename or power loss remain separate. CAPTURE_SUPPORTED=false.
OverallTodo. work/task155-pending-manifest-ui-{verification,recorded-check,final-rehash,next-work}.json.


2026-11-08 / TASK-0155 turn162: partial native package through host Java and an actual Android document provider.
Host-Java and the existing isolated API36 Android document/provider fixture now
back up161's exact11file213372B partial package, including the named4498B manifest
orphan. ZIP215980B/SHAd989983ff00986221dbcddebe53254013759ed1ecc8111a4dd174f9794263904
verified independently; host/Android bytes match in this case.6actual provider
jobs succeed,4097B prefix resumes by211883B,2read-only repeats append0,14real
descriptors close. Source bytes/modes/mtime/IDs and partial manifest flags stay
unchanged. ZIP receipt is not media/session completeness. One retained preparation
error (adb status on stderr) was resolved by exact first-file verification and
continuing only missing uploads. Old product/18rooms/671archivefiles/59private
exports-journals/3public ZIPs/settings freshly preserved before/after;22private
probe files654294B copied before own uninstall. Crash buffers empty; initial
SystemUI ANR/Wait separately retained. Own SDK normally stopped. Production
Java/Rust/Cargo unchanged, no normal build/product start/sensor. This is the
shared Java engine/provider harness; actual Slint Android DocumentExport owner/UI
on this source is next, using a separate test-only app identity/private data.
Details [Android provider verification](android-document-provider-tests.md).
OverallTodo; evidence work/task155-partial-zip-verification.json.


2026-11-08 / TASK-0155 turn163: actual Android Slint document owner on the partial recording package.
A separate testOnly normal-client application ID now exercises the shipped Slint/
Java/Rust DocumentExport path on the11file213372B partial recording package.
Actual private folder selection and recording-export callback preserve all25
archive and11package files. Actual system picker/blocked-open Home cancellation,
explicit resume,2r-only repeats, normal Activity close/reopen and cold journal
restore pass; ZIP215980B/SHAd989983ff00986221dbcddebe53254013759ed1ecc8111a4dd174f9794263904.
3FDs open/close,rw1/r2. Partial flags and separate manifest orphan remain.
47private test files1216695B backed up before uninstall; original product,18rooms,
671archivefiles,59private export-journal files,3public ZIPs/settings preserved.
One preparation and2read-only collector failures retained/corrected without
replaying document actions. No production Rust/Java or admission-policy change.
See [normal Android owner proof](android-document-export.md). OverallTodo; native
Windows OS screen sharing remains an implementable parity gap to address next.


2026-11-08 / TASK-0155 turn164: owned Windows Graphics Capture input.
Separate async system-selection API and owned Windows SDR BGRA input now compile
with the normal Windows client. Actual WGC on a newly painted own640x360 window
passes full pixel checks, mailbox pressure, exclusive selection, explicit Stop,
Drop, reopen after join, resize and target-close retirement. Captured surfaces
never leave the worker; original compositor QPC times remain explicit raw input.
Creation-thread DispatcherQueue is required and tested through shutdown. The
activated GraphicsCapture module intentionally remains loaded for process lifetime
after two observed native unload crashes in earlier attempts. Five failed
window attempts and two compiler failures are retained; final contracts pass.
Normal picker UI, Screen-specific source/track/Recorder/live/clock wiring, HDR,
real desktop/monitor and platform acceptance remain open. No Android policy or
product data change. [Adapter contract and evidence](windows-screen-capture.md).


2026-11-08 / TASK-0155 turn165: actual Windows system picker and normal Slint screen preview owner.
Normal Windows Slint controls now own explicit OS selection and a separately
started local screen preview. An owned Windows.System dispatcher stays pumped
through actual picker return, capture join and shutdown before the loop quits.
The same compiled UI/production binding is exercised in two private GUI probes
with the actual OS picker and own synthetic target; no HWND interop shortcut.
Revoked late OK, native Cancel, selection without capture, explicit preview,
stop/no revival, restart, target-close, close during picker and native WM_CLOSE
during active preview pass. Three capture joins/347frame Close, no close errors.
Two480x270 UI image buffers each pass all388800RGB-channel comparisons.
Normal main also starts/closes normally with one fresh private profile, no source
or room. Four dev builds pass,3existing warnings in each normal client build.
This host's Cancel request does not dismiss the Windows picker; the UI explains
the required native Abbrechen. Screen track/Recorder/live/room time remain open.
[Contract and current evidence](windows-screen-capture.md).


### Windows Screen original boundary, 2026-11-08 (166)

Distinct kind=screen original metadata, exact even geometry, confirmed SDR
BGRA→NV12 and strict existing QPC admission now feed the real Windows codec/
joined writer in an own-window fixture. Actual missing SPS color/chroma flags
are corrected for this Screen contract; final MP4 signaling and the unchanged
software decoder are checked. No normal Screen source/Recorder/live enablement
yet: long static cadence/stop/segments, arbitrary color/HDR and session/preview/
dispatcher ownership remain open. No camera alias or Android/Clock relaxation.
The12-picture complete fixture is not full-session/platform parity acceptance.
[Contracts and evidence](windows-screen-capture.md#screen-original-format-clock-and-encoded-color-boundary).


### Windows Screen source ownership, 2026-11-08 (168)

Distinct volatile Screen source/Consent snapshot and normal Recorder Take binding
are implemented and tested through preparation, delivered Stop, cancelled-await
resumption after actual source exit, joined writer, reopen/export and interruption.
31focused checks and three actual own-window sets pass. Final13pictures cover
6250001µs; source provenance and production decode13/13verified. This does not
enable normal UI recording or RTC Screen live. Next: session-source retirement
before pumped UI dispatcher shutdown, explicit preview handover/color admission
and typed UI consent, then the separate live slot. Arbitrary SDR/HDR and earlier
physical/mobile/Apple/mixed limits remain.
[Detailed contract and evidence](windows-screen-capture.md#windows-screen-source-consent-snapshot-and-recorder-owner-168).


### Windows session/source retirement before Screen queue close (169)

The normal Windows close path keeps Slint pumping until the actual session
thread, Recorder sources and Consent have retired, then clears selection clones
before Screen dispatcher shutdown. Five ownership checks and three real UI
scenarios pass, including independently held synthetic audio/camera joins,
active Screen partial preservation and the normal launch_with/core session
close with a private profile. Normal product EXE built, not started; launch
smoke uses the frozen native-bin test harness. Preview handover, supported color
admission, normal recording UI and RTC Screen live remain open.
[Contract and evidence](windows-screen-capture.md#session-joins-before-screen-dispatcher-shutdown-169).


### Windows Screen preview handover and normal consent plumbing (170)

Normal Screen UI now shares Recorder source choice. Explicit generation/Selected
admission hands preview to immutable Screen Consent only after the actual native
preview join; revoke, room-lock races and closing retain correct ownership.
Generic source rows/removal and pending busy guards are wired. Eleven targeted
executions pass (eight source-choice regressions, three UI scenarios); five
capture joins/five frame leases closed without errors. The normal launch/core
actor/native-close smoke uses a fresh private profile and no source/room. Product
EXE built, not started. Two earlier asynchronous-close fixture assertions are
retained and corrected without changing product code. Ordinary color admission
is absent: normal Screen recording and RTC live remain disabled. Next: supported
color admission, then normal original/live and distinct RTC Screen integration.
[Contract and evidence](windows-screen-capture.md#selected-preview-handover-to-normal-screen-consent-170).


### Windows guarded SDR originals from normal Screen selection (171)

Normal explicit Screen original consent is now available for the advertised8bit
SDR subset. WGC FP16 input checks every used component for finite RGB in[0,1]
and exact opacity before linear-scRGB-to-sRGB conversion and the existing codec.
Extended color/alpha ends the source with preserved partial media; no tone map,
gamut clamp or static target-HDR claim. Six targeted executions pass, including
exhaustive FP16 domains, actual135200pixel comparisons with zero channel error,
guarded normal source handover/Take, legacy handover and normal launch close.
Normal product EXE built,not started; full actor mixed/source/RTC remains open.
Native FP16 conventions and physical HDR-display limits are explicitly recorded.
[Contract and evidence](windows-screen-capture.md#per-frame-guarded-fp16-sdr-original-selection-171).


### Independent core RTC Screen sending slot (172)

The core has a typed Screen capability independent of Camera, separate status/
error/sharing, sending slot2 and its own90kHz SSRC/time offset with the room
clock/CNAME. Pause, stale publication and replacement retirement are bounded by
the existing encoded queue.28targeted checks pass, including real local
ICE/DTLS/SRTP/SRTCP Screen pause/resume and existing audio/camera timing in both
SDP roles;8Link/runtime closes. Synthetic encoded payloads, no codec/capture.
Normal native live producer/permission UI/Screen reception remain absent, so
ordinary Screen live stays inactive. Normal guarded SDR originals are unchanged.
Product EXE built,not started. Next native shared-capture ownership and full
mixed actor integration. [Contract and evidence](windows-screen-capture.md#independent-encoded-rtc-screen-sending-capability-172).


### Native Screen live producer and explicit permission (173)

The normal Windows client now offers a separate Screen-live checkbox after the
guarded SDR source has been admitted. Original consent alone does not enable
live output. Consent.bind_screen runs before initial room/SDP negotiation;
the room binds the distinct core Screen handle. Pause/resume affects only that
feed. Camera identity, camera mute/slot and original quality remain independent.
Changing/removing/reconfirming a disconnected selection clears its live request.
Room close retires this permission with the actual recorder/Consent lifetime.
Late enablement of an initially inactive negotiated slot still needs future
renegotiation and is not offered by this UI.

IdleScreen owns one guarded FP16 capture for the immutable Selected identity.
Original preparation signals its publication/capture stop and awaits actual
source, capture and encoder retirement before opening the same lease. A second
capture is rejected Busy. During Take, the existing strict QPC/color bridge and
original cadence feed admitted NV12/presentation holds into a lossy independent
live tap. No second capture, preview RGB or original geometry/quality rewrite.
The original source also wakes at bounded intervals while prepared so a resumed
live feed can restart on unchanged content. Source retirement closes its tap.
Live encoder failure has no error return into original capture or its writer.

The shared native encoder mechanics now accept separately typed Camera/Screen
constructors. The internal common Video engine does not relabel Screen as Camera.
Screen has explicit SDR/709 encoder media attributes and the existing Screen
SPS/VUI signaling. Its live profile fits within640x360, preserves aspect subject
to even dimensions, never upscales, admits at most15fps and targets750000bit/s.
The queue holds one replaceable small image and a small held image; the encoder
keeps bounded lookahead. With the single admitted producer, at most five small
NV12 image copies can coexist across queue/hold/current/lookahead/conversion
(1728000bytes at640x360), excluding existing codec/native capture buffers.
Original FP16 textures, strict source/cadence buffers and encoder limits are
unchanged. This is not an overall GPU/process memory bound.

Static live presentation repeats a cached small image at500ms intervals on the
room-origin clock, requests IDR at2s presentation-time boundaries and rejects
stale permission revisions before encoding/publication. These are live
presentation timestamps; original captured QPC/source times remain intact and
original holds retain their existing provenance. Pause clears future core
publication immediately; already transmitted packets cannot be recalled.
Actual joins retain all Selected clones before the existing169 session/UI
dispatcher shutdown barrier. No timeout is treated as a successful join.

26targeted test functions pass:6shared encoder/camera,8choice/consent,4source
lifecycle,7recorder and1new own-window integration. Two functions are new.
The actual guarded capture/H.264/original integration uses one new fixed own-PID
window and synthetic session clock, directly driving adapters/Take. It observes
one captured frame per capture, six initial live access units and two IDRs with
2019480us spacing; static idle pause/resume, original takeover, static Take
pause/resume, forced live-only failure and return to idle all pass. Four actual
capture joins/four source-thread joins, four frame leases/four Close/no Close
errors, one target/creation-queue thread joined. Original keeps seven held
pictures in two saved Screen segments (2s+1.372667s,4226bytes total). Saved
metadata, media sizes and hashes are independently checked. No raw image saved.
The new Slint controls compile; this turn does not click them in a normal UI.
No current decoder/transport/full core actor with Screen/mixed peer acceptance
is implied. Existing172 core wire evidence and171 exhaustive color evidence
remain earlier evidence, not repeated tests.

Three native test builds pass (11existing warnings each). The first two were
superseded before any runtime test to add time-driven IDR and explicit Screen
SDR media attributes; their snapshots/binaries/logs remain. The checked test
build and normal Windows dev build use the682frozen inputs, source hash
0f72294095687ebc7863914c5c06903bb215f3127c26fa38d39e007727f304fb. Normal build44.70s/3existing warnings passes
offline/locked/jobs2 with debug/overflow checks. The normal x64 EXE was built,
not started: 56907776bytes, SHA256
92fecf32a6886fd66d756d1ef873e85ebf389680ff4c31ca970f8da3458400f7. No current compiler/runtime failure.
Earlier failed attempts and mutable/transitive evidence limits remain retained.

Report: work/task155-screen-producer-verification.json. Separate Screen receive
direction/decoder/presentation and full normal actor original/live/Stop/
disconnect/replacement sessions remain open, followed by compatible Web/native
peer acceptance. Current normal native Screen negotiation remains sendonly.
Prior physical Edge/thermal/sensor/Apple/signing/HDR/WCG/cross-display/calibration/
Web/export/import/retirement limits and Android capture gates remain. No SDK or
device refresh, real desktop/sensor/external-room capture, foreign process stop,
cleanup, commit, deployment, upload or attachment in this turn. Overall Todo.


### Separate native Screen reception and presentation (174)

The normal Windows room now owns a distinct incoming_screen::Screen capability,
separate from its incoming camera Video instance. It reuses the bounded incoming
video engine, H.264 assembler, software decoder and presentation rules without
sharing source rows, revisions, pause, errors or queue contents. It opens no
capture device or original file. Normal non-Windows builds keep this unavailable.
Windows incoming Screen viewing starts with the room and has its own pause/
resume button and Screen-labeled rows. This does not grant outgoing Screen or
camera capture permission; the173 outgoing checkbox remains separate.

The previous receive classifier accepted the first arriving video as camera.
Link.remote_slot now resolves the actual receiver track handle through the
MID-ordered negotiated transceiver slots. No remote track ID/label or arrival
order supplies its role. Unknown handles/kind mismatches fail the link instead
of becoming camera frames. Mesh routes slot1 to camera and slot2 to Screen,
with separate owned RTP readers. Audio/camera/Screen directions independently
combine send/receive capability into inactive/sendonly/recvonly/sendrecv.
Screen reception alone can offer recvonly, without local Screen capture.

Playback Port owns the additional Screen decoder task. It closes audio, camera
and Screen feeds before awaiting any owner; cancellation retains the tasks and
binding until actual completion. Both video roles use the same owned decoder
mechanics and audio-clock scheduling. Old binding/decoder output cannot retire
or publish into a replacement. Session reconnect clears Screen sources and
retires its reader with the Link. The169 normal session/selection/dispatcher
barrier and173 one-capture live/original owner remain unchanged.

Each role retains at most3peers x3encoded units,1MiB/unit, plus one320x180 RGB
row per peer and the existing bounded pending presentation. Across both roles
the queued encoded-unit budget is18MiB, and at most6software decoder instances
can coexist. Codec/native/UI allocations are additional; this is not a total
process-memory or CPU bound. H.264 Baseline admission remains <=1280x720; UI
conversion/publication <=320x180 and10fps. Missing/unsupported color remains
explicit diagnostic monochrome. No hidden increase of those limits to accept
larger Web Screen streams, and no original quality/resolution change.

38targeted functions pass:3incoming camera queue/lifecycle,2new Screen state/
Port lifetime,1new role-wire,7RTC,6mesh,5H.264,1prior Screen-send wire,
12native decoder/scheduling/lifetime and1new native UI/codec function. Five
functions are new. Both wire functions run both SDP roles over actual local
ICE/DTLS/SRTP. The prior sender regression also verifies SRTCP SR/CNAME. The new test sends Screen first and camera second from the
same peer: each role receives1camera/3Screen units in its own bounded feed.
The earlier Screen-send regression observes126RTP packets/1SR/CNAME per role,
pause/resume and camera_allowed=false. Four successful wire-role cases/eight
awaited owned Link/runtime closes, plus separate RTC lifecycle regressions.
The wire payloads are synthetic AVC-shaped bytes, with valid bounded SPS;
they are not OS-decoded pictures or a full Mesh/core actor/peer acceptance.

The native tests cover an old held Screen decoder, cancelled actual join and
new binding while the old owner returns. Its stale output/drop cannot clear
the replacement; Screen pause leaves the camera image live. The UI/codec case
uses synthetic NV12 -> actual SDR H.264 encoder -> normal Screen decoder owner
and separate shown Slint model, twice through pause/resume. Eight encoded
access units,320x180 output, confirmed color path (not monochrome). Gray mean
99.997552 vs independent inverse709/sRGB expectation100.487212, absolute mean
error0.489661 within the4-code tolerance. This is a mean on a synthetic gray
fixture, not maximum per-pixel error, physical calibration or HDR acceptance.
Direct UI callbacks verify independent camera/Screen pause and relabeling of
both rows after a participant rename/disconnect. Both bindings release after
their actual owners return. The test opens its own Slint window and populates
models; no mouse interaction, event-loop render receipt, scanout or normal
full session is claimed. No captured screen/sensor content or raw image saved.

One initial core test build failed with E0271: sender and receiver join handles
had different result types in one teardown iterator. Separate typed abort/await
loops fix the new test. Product and prior-test bytes are identical across this
correction; failed source/logs remain, no failed-build executable was staged.
The checked core test build, native test build and normal Windows dev build
pass with respectively1existing server deprecation,11existing and3existing
warnings. Recorded completions: Finished `test` profile [unoptimized] target(s) in 57.60s; Finished `test` profile [unoptimized] target(s) in 1m 59s; Finished `dev` profile [unoptimized] target(s) in 1m 18s.
All final builds use685frozen inputs, source hash2713418f380644c5adf1c86d426db4f4df54f39f4335e629ed11c8e05bbb5f78,
offline/locked/jobs2,opt0/debug/overflow checks. The normal x64 EXE was built,
not started: 57207808bytes/SHA256
e3cdde18265c4a2175166ecfc30eee9a2d1317fd225fc6caf52ca04a7814570e. Current final cases pass; all build
attempts green=false because the initial test-only failure is retained.

Report: work/task155-screen-receive-verification.json. Next: normal full core
actor with Screen original/live/receive plus camera/audio, real room state,
Stop/disconnect/replacement/reconnect; UI outgoing consent/close; compatible
Web/native peer acceptance. The lower-level wire and native codec/model cases
do not yet form one full RTC->OS decoder->normal session proof. No SDK/device,
unchanged source/color/capture/broad suite or physical sensor test repeated174.
Earlier173capture/original and172sender evidence remain earlier evidence.
Prior physical Edge/thermal/sensor/Apple/signing/HDR/WCG/cross-display/calibration/
Web/export/import/retirement limits and Android capture gates remain. Foreign
Cargo activity was observed and left untouched; no global host quiet claim.
Dirty main, .env, manifests/Cargo.lock, keys, old APK and prior evidence retained.
No cleanup, external messages/rooms/peers, commit, deployment, upload or attachment.
Overall Todo; independent implementation and acceptance work remains.


### Normal native Screen/camera/audio session integration (175)

One new explicit Windows integration function drives two normal run_with_media
actors, the normal media_recorder factory and source_choices Consent, real local
coordinator HTTP/WebSocket state, Mesh and actual ICE/DTLS/SRTP media. The host
uses guarded FP16 capture of a newly created own fixed window plus synthetic
camera/microphone adapters; the second native participant uses synthetic camera/
microphone adapters and its own archive. No physical camera, microphone, desktop
or speaker is opened. Audio passes through the normal Opus encoder/decoder/mixer
to an explicitly silent test output. Camera and Screen use actual native H.264
encoders and normal software decoder owners. These are two Windows native peers,
not a Web/native, mobile, Apple or physical-device interoperability acceptance.

The regular all-participants source/archive readiness and common record.prepare,
record.start, record.stop paths are exercised. The first normal Stop finishes
three host sources and two guest sources as Saved. After both application actors end, reopening and scanning the
host archive verifies complete coverage and media checksums for all three kinds.
The test then pauses/resumes Screen independently of ongoing camera/audio,
pauses only the remote Screen view, disconnects through the actual room owners,
waits for both old video rows to retire, changes the guarded own-window selection,
explicitly grants Screen live again and reconnects the same saved room/participant.
Both camera and Screen obtain new stream identities. A second take is interrupted
by normal disconnect; saved partial segments remain, and every first-take segment
descriptor/checksum remains unchanged. Selection is unlocked only after room
closure; both selected items are idle before release and both own target/creation-
queue threads are joined. This observes the normal lifetime boundary, not a new
numeric count of internal capture/codec/link joins or a cancelled-close stress
test; earlier169-174 cancellation/generation proofs remain separate evidence.

Decoded Screen images have actual RTP timestamps, a fresh output association
and a received sender clock at initial and reconnected reception. Observed
thumbnails: 320x180 and
320x180;
monochrome=false in both. Non-silent samples reached the synthetic output:
87360 initially and
552000 after reconnect. These are
software publication/output observations, not DAC position, scanout receipt,
physical AV synchronization, calibrated color/HDR or latency measurements.
The fixture camera is explicitly320x180/10fps; production selected camera
profiles and original Screen geometry/quality/color/clock/cadence remain intact.

Nine targeted functions pass: the new full session function and eight existing
source-choice/consent regressions. The regressions used the earlier final test
binary; only the new function changed for the selected run. The first compile
attempt failed with three E0603 diagnostics (private session module instead of
public exports) and one E0624 (private store helper). The test now uses public
exports and the ordinary Archive command. A successful checked build was
superseded before execution to follow actual receive defaults and coordinator
readiness, require a fresh sender-clock association and await both Stop results.
The first executed session failed in fixture archive selection: the selected
test directories did not exist. Creating those fresh fixture directories matches
the ordinary picker contract. The next run passed first Stop/live pause but
correctly received Busy when the test tried to reopen the still-owned archive
while the application actor was disconnected. The fixture now compares its own
finalized files read-only and waits for both actual actor shutdowns before
acquiring a new Archive for full scan. The exclusive lease remains unchanged.
Both failed source snapshots, binaries, runtime roots and
logs are retained. Product and previous tests did not change in these corrections.
All selected final runtime cases pass; not all attempts were green.

686 inputs frozen, source hash 84393d7fff52816dc70540f62ddafff93ee1ae239e29af08ce306fb1a992b960.
Frozen selected native test and local coordinator binaries were run; the normal
x64 product EXE was built but not started: 57207808
bytes / SHA256 c2ab782aa64ebf259e08be422a9453679c12b013ac6c7a418ec5dcac040c5e1f. Builds are offline/locked/
jobs2, opt0 with debug assertions and overflow checks. Existing warning counts
and actual durations are in the recorded build receipts. The server's production
inputs are byte-identical across the test-only refinements. The isolated own
coordinator is terminated only after the native test process has ended; that
server-process stop is not claimed as a graceful server shutdown.

Report: work/task155-screen-session-verification.json. All declared current and
carried pins are rehashed separately; historical transitive evidence is not fully
rehashed and the earlier124 mutable-binary limit remains. Three existing docs
retain before-copies and historical sections. No broad/SDK/device suite, physical
Edge/thermal/HDR/color calibration, sensor, Web or Apple acceptance is inferred.
Android capture gate remains false. Dirty main, manifests/Cargo.lock, .env, keys,
old APK, user/private data and previous immutable evidence are preserved. No
foreign process stop, cache cleanup, external room/peer, upload, commit, deployment
or attachment. Overall Todo: ordinary outgoing Screen consent/close UI acceptance,
compatible Web peers and the remaining original task phases still need work.


### Production Screen consent input and normal active close (176)

ScreenLiveControls is now one shared Slint component for the Studio screen section
and a small programmed input fixture. It retains the separate live checkbox,
bounded profile explanation, status/error and pause/resume button. The Studio
forwards the same properties and callbacks. Both enabled state and callback
forwarding now use the same private choose/toggle permission conditions. A
programmed Space event to retained focus had emitted a fifth toggle callback
after the widget was disabled during close. The existing DeviceUi closing guard
already rejected that action; no resumed capture was demonstrated. The component
boundary now rejects it as well. No core source permission, room, capture, color,
clock, quality, original format, queue or Android capture gate was loosened.
The empty-recorder label now says no source is authorized instead of incorrectly
listing only camera/microphone. A cfg(test,windows) launch hook does nothing
unless the explicit fixture installs its own scenario.

The selected new function runs the actual normal launch_with UI, normal
run_with_lifecycle actor, media_recorder factory, volatile Consent and169
SessionClose/ScreenUi dispatcher boundary. One newly created own fixed window is
admitted through test-only own-PID interop and the normal guarded SDR policy.
Original authorization uses the normal Studio callback. Programmed Slint pointer
and keyboard events target the same production control component in a separate
small fixture window, whose properties/callbacks bridge to the real Studio.
This verifies the shared widget input path plus actual normal bindings/owners;
it is not an external OS-mouse click through the Studio ScrollView, a repeated
system picker, physical display scanout or normal standalone product-EXE launch.

Checkbox is disabled before Original consent; on/off/on yields exactly
3 choices and stays locked in the room. Original
consent alone does not grant live send. Four Space activations pause/resume live
before and during Original capture; the first Original still finishes complete.
A second active take is closed through Slint CloseRequested and the actual normal
close callback. Closing inputs forward no additional choose/toggle events.
380 scenario timer ticks, 2 after close, and the
existing UI loop continue until the normal session thread joins. Selection is
retired once, then the creation dispatcher shuts down. The private profile and
archive reopen only after launch returns; the own target thread joins. First
Screen take: 2 segments, complete verified coverage,
zero scan issues. Interrupted take: 1 saved
segment(s), explicitly incomplete. Durable final tails are not invented.

15 selected functions pass: new input/active-close function,8 existing consent
regressions,5 SessionClose lifetime/error tests, and1 existing normal launch
smoke. The smoke separately posts native WM_CLOSE to its own window with no room
or source, awaits the actual normal actor/thread, and reopens the private profile.
It verifies the no-scenario hook path; it does not turn the active-close input
case into an OS-mouse or active native WM_CLOSE acceptance. No physical sensors,
desktop capture, audio output device, external room/peer or Web interop are used.
Earlier175 mixed native transport/codec/original and169-174 cancellation/capture/
color evidence remain earlier evidence, not repeated broad suites.

The external Computer Use runtime failed three getState initializations with
"failed to write kernel assets: path not found (os error3)", including a retry
after one reset. Skill/guidance/API/confirmation instructions were read; no app
input was issued through that runtime. External mouse/picker acceptance remains
open. The first compile attempt failed because the new macro imported the shared
Slint file relative to the wrong directory; the import now resolves relative to
the test file. Product inputs stayed unchanged for that correction. The first
executed input fixture reached closing then failed its fifth-toggle assertion
and did not end. Only its exact pinned own process was terminated; failed-run
capture/codec/owner joins are not claimed. Native wrapper then ended its owned
local coordinator. Failed binary, root, snapshot, logs and stop receipt remain.
The selected test now catches its timer assertions, requests normal close and
fails outside the event loop after actual owners retire. Product fix is the
shared callback condition above. All selected final cases pass; all attempts
were not green. No foreign process was stopped.

688 frozen inputs; source hash 9c81cbe2f67b87bf56b897159a7fa6a5a1d24dda070233cf4afb234b4c305508.
Successful native test builds and the normal Windows build are offline/locked/
jobs2, opt0 with debug assertions and overflow checks. The already pinned175
local coordinator binary is reused after checking every declared server/core/
manifest/lock input remains byte-identical. No server/SDK/device rebuild was
needed. Normal x64 product EXE built, not started: 57236992
bytes/SHA256 1ff5c6ec5f66279dc2f42f05b8aac3c47140655f31cbff88aa5c672c68ad3ea7. Own coordinator process is
terminated after the native test exits, without claiming graceful server shutdown.

Report work/task155-screen-consent-verification.json carries exact builds, cases,
profile, saved media hashes and lifecycle evidence. Three docs retain before-
copies. Dirty main,.env,manifests/Cargo.lock,key,old APK/user/private data and
previous evidence are preserved. All declared final pins are rehashed separately;
historical transitive evidence and earlier124 mutable-test-binary limits remain.
No cache cleanup, upload, commit, deployment or attachment. Overall Todo: compatible
Web/native Screen peers and remaining platform/physical task work continue;
external mouse/picker and physical AV/color/HDR/Edge thermal/sensor/Apple evidence
are still open, with Android capture gate=false.


### Explicit compatible Web Screen live and normal mixed peers (177)

The Web Studio exposes an explicit, initially off "Screen-Live für Native ·
max. 1280×720" choice alongside the live-camera economy choice. Only the sent
Screen encoder is scaled; both source dimensions are considered, including
portrait/ultrawide sources, with the existing maximum15fps/1.5Mbit/s profile.
Original capture tracks are never constrained or replaced for this choice.
The existing default Web Screen profile remains available when it is off.
Native H.264 Baseline admission, bounded queues, geometry/color/clock/original
policies, source ownership and Android capture gate remain unchanged.

Screen attachment and profile work share the existing per-link parameter queue.
In compatible mode the source is detached while parameters are applied, and is
attached only after a successful profile update, for the still-current source,
unpaused state and active link. Before negotiation supplies encodings it stays
detached; after the local answer or remote answer the queued Screen work is
retried. Rejected parameters leave it detached with a visible live-profile error.
Changing sources or mode while a profile awaits cannot attach the obsolete source.
Already transmitted network packets cannot be retracted by a later choice.

20 selected Web mesh cases pass (13 previous and7 new parameterized cases):
4K/portrait/ultrawide bounds before attachment, pause/resume, pending negotiation,
rejected profile, retired link and replacement during an awaited profile. Tests
verify no applyConstraints on the shared originals. Typecheck and an isolated
production Web bundle plus existing offline-cache source generation pass;
7 output files stay in a new work directory, existing dist/client is untouched.
The production bundle is built, not served or published in this test.

One new native test function executes two SDP-role cases against the actual
production Web RoomClient/LiveMesh/Studio in headless desktop Edge157.0.4341.42.
It reuses175's normal run_with_media/recorder/Consent test actor, actual guarded
FP16 capture of a new own fixed HWND, native H.264/Opus encoders, actual normal
RTC/ICE/DTLS/SRTP and software camera/Screen decoders. Generated native camera/
microphone and generated Web canvases/oscillator replace real devices. Native
audio writes only to the explicit silent test output; the browser is muted.
Only a new own loopback coordinator and fresh private profiles are used.
The production Web compatibility button receives a programmed DOM click.
This is no external native mouse/system-picker, physical audio/scanout or
normal standalone native product-EXE acceptance.

In each role, Web Screen arrives before its camera exists and decodes natively
to320×180; camera and audio then arrive separately, with non-silent software
samples. Native Screen receive pause clears its frames while camera/audio
remain enabled. Web source3840×2160 remains unchanged with live scale3; replacement
1080×1920 remains unchanged with scale8/3 and decodes natively to101×180.
Actual reliable-channel closure rebuilds the mixed link; both reliable channels
reopen and new camera/Screen stream IDs decode. Web decodes native H.264 camera
and Screen plus nonzero Opus samples/energy before and after rebuild. Both normal
native actors retire media before selection release, reopen the private archive
after actor shutdown and join their own target/creation-queue thread. No numeric
internal capture/codec/link join counts are inferred. Selected mixed run45.758s,
no forced native stop, zero remaining owned child processes and zero Web
unhandled/CSP exceptions. Coordinator/Vite are ended after native completion;
graceful coordinator shutdown is not claimed.

Web-to-native pictures use the existing diagnostic monochrome path, preserving
the receiver's refusal to guess unsupported/unspecified color metadata. This
proves bounded H.264 reception and role/lifetime routing, not faithful Web color,
HDR/WCG, calibration, physical AV sync or full mixed parity. No Original take,
mixed Original ACK/transfer/export or crash-recovery case is run here;175/176
Original evidence remains earlier evidence. The original source settings and
unit contracts are retained, not a new end-to-end original-quality acceptance.

Two earlier failures remain: initial typecheck TS2367 kept a closed-state
narrowing across await; a shared current-link runtime predicate fixes it.
The first mixed setup supplied a native backend Origin different from the own
coordinator PUBLIC_ORIGIN and was correctly rejected before room/capture start.
Only the new runner now sends native HTTP/WS through its own Vite origin.
That failed native test performs ordinary owner/selection/target cleanup before
reporting its error; no forced native stop. Product Web/native bytes did not
change for the runner correction. All selected final cases pass; all attempts
were not green. Failed logs, binaries, snapshots and roots are preserved.

690 frozen inputs, source hash ce63c69f3469e62c4c03d909637e9f2f050555cd5e0424b739d8355fe0fc1e90. Native test build
offline/locked/jobs2/opt0/debug+overflow:2m11s,12 existing test warnings. The
native compilation inputs were byte-compared after the TS/runner corrections;
the exact frozen binary is reused.175 coordinator and176 normal native EXE
are reused only after declared compiled inputs match; no new normal native,
SDK or device build. Normal native EXE is not started. New production changes
are Web mesh + Web Studio; other changed/new repo files are explicit test code.

Report work/task155-screen-interop-verification.json, before-copies of these
three docs and independent final hashes retain the evidence. Dirty main,.env,
manifests/lock,key,old APK/private data and historical evidence remain. Foreign
Cargo work is observed and untouched. All declared pins are checked, without
claiming every historical transitive byte or recovering the earlier124 mutable
test binary. No real desktop/sensors, external peer, cleanup, commit, deployment,
upload or attachment. Overall Todo: next normal mixed Screen Original recording,
ACK/transfer/export and remaining platform work. Web color, native external
mouse/picker, physical Edge/thermal/sensor/Apple/HDR and previous limits remain.

## TASK-0155 / 178: Gemischte Screen-Originale, bestätigter Transfer und Export (08.11.2026)

Der normale native MP4-Exporter verarbeitet jetzt auch die begrenzten flachen
AVC-Originalsegmente des Webrecorders. Der neue durchgehende Mischtest verwendet
den normalen run_with_media-Actor mit Recorder-/Consent-Factory und den
Produktions-Webclient. Native Slint- und Web-Produktoberflächen änderten sich
in diesem Schritt nicht;176 bleibt der frühere Beleg der normalen Slint-Steuerung.

Der erste Produktfehler war Unsupported beim nativen Export empfangener Web-
Originale: deren Zeitbasis ist 57600Hz, ihre avc1-Konfiguration enthält zusätzlich
colr/nclx und btrt. Ein weiterer tatsächlicher Datensatz hat120976Header-Ticks
gegen120975STTS-Ticks bei2100272us zugesicherter Segmentdauer. Der installierte
Webmuxer rundet Endposition und letzte Sampledauer unabhängig voneinander.

Der eigene Index akzeptiert1000..1000000Ticks/s. Bei nativen1000000Ticks/s
bleiben Header, STTS und zugesicherte Dauer exakt. Bei anderen akzeptierten
Zeitbasen dürfen Header und STTS höchstens einen Tick differieren; beide müssen
zusätzlich innerhalb ceil(1000000/scale)+1us zur zugesicherten Dauer liegen,
also höchstens1001us. Kumulative Positionen werden mit geprüfter u128-Arithmetik
in Mikrosekunden umgerechnet; nur die letzte Dauer gleicht diese begrenzte
Quantisierung an das zugesicherte Segmentende an. Keine erfundene Genauigkeit
unterhalb eines Quellticks. Hashprüfung, Mengen-/Speichergrenzen, flaches
Einspur-AVC, Verzicht auf B-Frame-Umsortierung, Leases, Abbruch und atomare
Veröffentlichung bleiben bestehen. Unbekannte Strukturen werden abgewiesen.

Eine strukturell geprüfte11-Byte-nclx-Nutzlast wird einschließlich Full-Range-Bit
erhalten; reservierte Bits müssen Null sein. btrt ist auf12Nutzbytes begrenzt.
Farbkonfiguration gehört zur Gruppengleichheit und zum Konfigurationshash;
ohne colr bleibt der bisherige Hash unverändert. Weil mp4-0.14.0 kein colr-Feld
schreibt, ergänzt ein begrenzter Writer ausschließlich den letzten moov der
eigenen neuen temporären Exportdatei. mdat und AU-Offsets ändern sich dabei
nicht. Fsync, erneuter Index und sämtliche AU-Hashes werden vor Publikation
geprüft. Quelldateien, Abhängigkeiten, Manifeste und Lockdatei bleiben erhalten.

Der finale Mischlauf dauerte87,050s. Beide Hostrollen zeichnen Kamera, Screen
und Audio auf beiden Teilnehmern auf. Native: eigenes guarded FP16-SDR-HWND
640×360, synthetische Kamera320×180 und48kHz-Mikrofon; Web: generierte Kamera
640×360, Screen1920×1080 und Oszillator. Separates Web-Screen-Original-Consent
wird ausdrücklich über den normalen Setup-Schalter aktiviert. Das vorhandene
kompatible Liveprofil verändert die Originalquellen nicht. Headless-Desktop-
Edge157.0.4341.42, eigener Koordinator, isolierte Profile, Loopback, stumme
native Ausgabe und stummgeschalteter Browser; keine fremden Räume/Teilnehmer,
echten Desktop-/Sensorinhalte oder Lautsprecher.

| Host | RTC-Neuaufbau | Transfer nach bestätigtem Teilbestand | Endexport |
| --- | --- | --- | --- |
| Native | während Aufnahme und nach erstem bestätigten Mediensegment |17von30Dateien neu angefordert,13bereits geprüfte wiederverwendet; genau ein endgültiges ACK | sechs Medien aus zwei vollständigen Teilnehmerpaketen; normaler nativer Sitzungsexport und Wiederholung bytegleich |
| Web | während Aufnahme und nach erstem bestätigten Mediensegment |17von27Dateien neu angefordert,10bereits geprüfte wiederverwendet; genau ein endgültiges ACK | sechs Medien im normalen Web-Sitzungsexport; Kataloge/Chunkhashes und wiederholte Medienhashes geprüft |

Jeder Fall behält dieselbe Take-ID über den ersten Neuaufbau. Vor dem letzten
ACK sind weder fertiger Transfer noch endgültiger JSON-Empfangsbeleg vorhanden.
Die empfangenen öffentlichen Originaldateien stimmen nach Größe und Hash
überein. Native interne .sequence-Reservierungen gehören zur Wiederaufnahme
am Ursprung; der neue Test vergleicht das öffentliche Wiremanifest separat
und kontrolliert zugleich alle nativen Quelldateien vor/nach ACK/Export.
Webgast-Rohdaten werden nach dauerhaftem Empfangsbeleg gemäß vorhandener
Regel entfernt; der Transferkatalog bleibt erhalten. Webhost exportiert über
die normale gebundene exportAll-Funktion samt vorhandener Katalog-/Retirement-
Regel. Nur der automatische Aufruf ist während der Beobachtung zurückgestellt.

Alle zwölf Medien werden unabhängig mit Browser/Mediabunny gelesen: AVC,
Originalmaße, Frame-/Samplezahlen, Dauer, F32-WAV, endliche nichtstumme Samples
und bekannte Fixturepixel. Je Fall schließen die tatsächlichen normalen
Medienbesitzer vor Auswahlfreigabe; nach Actor-Shutdown wird das Archiv erneut
geöffnet und auf Vollständigkeit, Coverage und null Issues geprüft. Eigenes
Zielfenster und Erzeugerqueue werden beendet. Kein numerischer interner
Capture-/Codec-/Link-Join-Zähler abgeleitet. Null Web-Unhandled-/CSP-Fehler,
kein erzwungener nativer Prozessstopp, null verbliebene eigene Kindprozesse.

38 abschließend ausgewählte Testfunktionen bestehen:15Videoexport-,10Aufnahme-
export- und11Sitzungsexport-Fälle, ein expliziter Replay eines unveränderten
eigenen früheren Fehlerbestands sowie eine Mischfunktion mit beiden Rollen,
vier tatsächlichen RTC-Neuaufbauten und zwölf dekodierten Endmedien. Die neue
Videoabdeckung prüft Zeitbasis/Farbe/AU-Erhalt, unzulässige Zeiten/Farbstruktur
und die eng begrenzte unabhängige Header-/STTS-Rundung. Drei neue reguläre
Videoexport-Fälle; frühere Tests bleiben Bestandteil der15. Replay kopiert
68Dateien/3542369Bytes lesend in ein neues Archiv und prüft zwei vollständige
Teilnehmer, sechs Medien und stabile Wiederholung; die Quelle bleibt hashgleich.

Sieben frühere Mischversuche bleiben mit Logs, Binaries, Ablagen und Eingaben
erhalten: fehlendes separates Web-Original-Consent; im schmalen Headless-Layout
nicht montierter Setup-Schalter; falsche Erwartung einer verschwundenen
Katalogzeile nach Raw-Retirement; tatsächliche native Zeitbasis-/colr-Ablehnung;
tatsächliche1Tick-Header-/STTS-Abweichung; falsche Vite-Adresse aus Windows-
Extended-Pfad; falsche Gleichsetzung privater nativer Reservierungen mit dem
öffentlichen Transfermanifest. Die letzten beiden korrigieren ausschließlich
den neuen Prüfrunner. Kein Versuch erforderte einen nativen Force-Stop;
Fehlerfälle erledigten den normalen Besitzerabschluss. Alle final ausgewählten
Fälle bestehen; nicht alle Versuche waren erfolgreich.

693 eingefrorene Eingaben, Quellenhash 8d649449976ad3c84773794edcf1994c71e3d6e7954ceae91798e4e2814d2591.
Core-Testbuild1m13s/eine bisherige Server-Devdependency-Warnung; nativer
Testbuild2m05s/zwölf bisherige Warnungen; regulärer Windows-AMD64-Build1m37s/
drei bisherige Warnungen. Offline/locked/jobs2, opt0, Debug-/Overflow-Prüfungen,
kein Inkrementalbuild/keine Debuginfos. Exakte native/core-Testprogramme ausa5
nach vollständigem Eingabenvergleich weiterverwendet, als nura6/a7-Prüfrunner
angepasst wurde. Koordinator aus175 nach direktem Server-/Manifest-/Lockabgleich
wiederverwendet; der normale Server hängt nicht von native-core ab. Kein neuer
Web-Produktbuild bei unveränderten Web-Produktquellen. Rustfmt der sechs
betroffenen Rustdateien, Prettier des neuen Runners und git diff --check bestehen.
Neue reguläre EXE gebaut und unveränderlich kopiert, nicht gestartet oder verteilt.

Bericht work/task155-screen-original-mixed-verification.json, Vorherkopien der
drei Dokumente und separater Abschlussabgleich halten die Belege fest. Dirty
main, .env, Manifeste/Lock, Schlüssel, alte APK, private Daten und historische
Belege bleiben erhalten. Jeder deklarierte finale Pin wird geprüft; keine
vollständige Nachprüfung aller historischen transitiven Bytes und keine
Wiederherstellung des früheren124-mutable-Testbinary-Belegs behauptet.

Web→Native-Live bleibt diagnostisch monochrom. Erhaltene Exportfarbmetadaten
und Fixturepixel belegen keine physische Farb-/HDR-/WCG-/AV-/Scanout-Kalibrierung.
Dieser Schritt prüft RTC-Verbindungswechsel, keinen Prozesscrash oder echten
OS-Suspend. Externe native Maus/Systempicker, physische Edge-/Thermik-/Sensor-
und Apple-Abnahmen sowie weitere Plattformadapter bleiben offen. Android-
Capture-Gate unverändert, kein SDK-/Gerätebuild oder Gerätezustandsrefresh.
Keine Bereinigung, fremden Prozessstopps, Commits, PRs, Deployments, Uploads
oder Anhänge. Gesamtticket weiter Todo: als Nächstes Wiederöffnung der gemischten
Bestände nach beiden Prozessneustarts mit stabilem Teiltransfer-/Exportfortschritt,
danach weitere unabhängige Plattformarbeit. Die vollständige Abnahme bleibt offen.

## TASK-0155 / 179: Originale nach Prozessneustart (08.11.2026)

Neue explizite Prüfung in tests/windows-screen-live/restart_tests.rs und
scripts/native-screen-originals-smoke.mjs: beide Hostrollen, je drei native
Testprozesse mit normalen Medien-/Store-/Archivpfaden und drei Browserprozesse
mit demselben gespeicherten Profil. Nach bestätigtem Teiltransfer regulär beendet,
gespeicherte Identitäten und Ablage wiederhergestellt, Transfer fortgesetzt und
nach einem weiteren Neustart Export/Kataloge erneut geprüft. Zwölf Endmedien,
keine veränderten nativen Originaldateien, sechs native und sechs Browser-Exit0.
Bisherige Mischprüfung mit beiden Rollen bleibt erfolgreich; zusammen zwei
Testfunktionen in sieben nativen Testprozessaufrufen und24dekodierte Medien.
Nur Testcode geändert;467Produkt-/Manifest-Eingaben unverändert, reguläre
Produkt-EXE nicht gestartet. Details einschließlich geordneter Abschlüsse,
DEV-Diagnoseablage, ausgebliebener harter Crash-/OS-/Picker-/Gerätenachweise und
Vorbereitungsfehler stehen im Abschnitt179 von docs/verification.md und in
work/task155-screen-process-restart-verification.json. Gesamt weiter Todo.

## TASK-0155 / 180: Raumzugang nach hartem Abbruch (08.11.2026)

Ein gezielter harter Abbruch zeigte vorhandene Originale, aber fehlenden
localStorage-Raumzugang. Web-Zugänge werden nun vor dem Socketaufbau mit einer
abgeschlossenen strict-IndexedDB-Transaktion gesichert und beim Raum-ID-Link daraus
wiederhergestellt. Cache/Altdatenmigration bleibt möglich; Speicherfehler ersetzen
keine bestehende Identität. Beide Hostrollen nach harten Abbrüchen und als Regression
nach geordnetem Neustart bestanden: vier Fälle/24 dekodierte Medien, zwölf native
Prozessaufrufe mit zehn normalen Testabschlüssen und zwei absichtlichen Abbrüchen.
23 Unit-Tests, Web-Typprüfung und isolierter Produktionsbuild bestanden. Drei frühere
Fehlerläufe erhalten: verlorener Raumzugang behoben;17 µs-MP4-Grenze bei57.600 Hz im
Test auf Containerauflösung korrigiert,202 Bilder/acht Gegenproben geprüft. Der
Livezustand nach Kanalneuaufbau wird im Test nun gemeinsam und begrenzt erwartet,
der erste Zustand protokolliert. Native-/
Core-/Server-Produkt unverändert. Kein normaler Slint-UI-, laufender Aufnahmecrash-,
OS-/Powerloss-, Picker-/Sensor-/Thermik-/Apple-Nachweis. Details, Abbruchbesitz,
Grenzen und Bericht im Abschnitt180 von docs/verification.md und
work/task155-screen-hard-abort-verification.json. Gesamt weiter Todo.

## TASK-0155 / 181: Browserabbruch bei laufender Aufnahme (08.11.2026)

Eigene Web-Dreiquellenaufnahme als Host und Gast nach bestätigten Segmenten hart
beendet und über dasselbe Profil/Identität/Handle wieder geöffnet. Gesicherte
Segmente und Rohdateien erhalten, Unterbrechung/Teilbestand sichtbar, kein
automatischer Neustart und keine falsche Aufnahmevollständigkeit durch Transfer-ACK.
Coverage-Issues bleiben jetzt auch nach Export im Runtime-Inventar; damit werden
unveränderte Teilmedien bei Wiederholung nicht erneut gemuxt. Zwei Abbruchfälle und
zwei normale Regressionen:30 unabhängig dekodierte Medien;61 Unit-Tests, Typprüfung,
Produktions-Webbuild und Formatprüfungen bestanden. Vier Fehlerläufe mit drei
korrigierten Testannahmen und einem Produktfehler erhalten. Native Gast exportiert
nur eigenen Teilnehmerbestand, Host prüft die teilweise Sitzung. Kein nativer
Hard-Abort während Aufnahme, Slint-UI-, OS-/Powerloss-, physischer Geräte-/Thermik-/
Apple-Nachweis. Details/Grenzen in docs/verification.md Abschnitt181 und
work/task155-screen-recording-abort-verification.json. Gesamtticket weiter Todo.

## TASK-0155 / 182: Nativer Aufnahmeabbruch und ehrlicher Resume-Status (08.11.2026)

Eigenen nativen Dreiquellenrecorder während laufender Aufnahme als Host und Gast
hart beendet, Webbegleiter weiterlaufen lassen und dieselbe Identität/Archivwahl
regulär wieder geöffnet. Verifizierte Segmente und private Schreibreste erhalten;
kein automatischer Aufnahmestart. Veraltete recording-Meldung blockierte im ersten
Versuch done und Transfer. Core behält jetzt die Aufnahme-ID und meldet diesen
exakt gebundenen fehlenden Recorderauftrag als partial, ohne Archivabschluss oder
Quellzahlen zu erfinden. Native partial + Web saved wird vor Transfer regulär done.
44 Core-Tests, beide Abbruchrollen und normale Mischregression bestehen: vier Fälle/
30 dekodierte Medien, wiederholte Exporte stabil. Windows-Produkt und Tests gebaut,
normale Slint-UI nicht gestartet. Zwei Laufzeit- und ein Compilefehler erhalten;
keine OS-/Powerloss-/exakte Schreibgrenzen-/physische Plattformabnahme. Details in
docs/verification.md Abschnitt182 und work/task155-native-recording-abort-verification.json.
Gesamt weiter Todo.


## TASK-0155 / 183: Prozessabbrüche an nativen Segment-Commitgrenzen (08.11.2026)

Zehn eigene synthetische Fälle prüfen tatsächliche Prozessabbrüche: Audio, Kamera
und Screen jeweils bei MediaSynced und MediaPublished vor ReceiptPublished, dazu
Audio nach ReceiptPublished, ohne Finalisierung, mit beschädigtem Staging und mit
einer kollidierenden Zieldatei. Sechs verifizierbare Kandidaten regulär repariert;
alle zehn älteren bestätigten Segmente bytegleich erhalten. Unfinalisierte oder
widersprüchliche Reste bleiben unbestätigt und erhalten. Aufnahme bleibt partial;
kein completion.json erfunden. Teiltransfer und wiederholter Export sowie dritter
Prozessstart geprüft. 199 bestehende Originaldaten-Tests bestanden, zwei ignoriert;
20 normale Prozessabschlüsse und zehn geplante Abbrüche im finalen Integrationslauf.
Produktlogik unverändert. Explizite Archive::recover-API im Test verwendet; der
Reparaturaufruf ist noch nicht über einen normalen nativen Session-/Slint-Bedienpfad
angebunden. Keine neue RTC-/Slint-/Capture-/Web-/Geräteabnahme. Zwei frühere
Testannahmen korrigiert, Fehlerbestände erhalten. Details in docs/verification.md
Abschnitt183 und work/task155-native-segment-crash-verification.json. Gesamt Todo.


## TASK-0155 / 184: Native Archiv-Reparatur über die normale Oberfläche (08.11.2026)

Die bisher nur explizit im Test verwendete Segment-Reparatur ist jetzt nach dem
Trennen über die normale Originalauswahl erreichbar, ohne zusätzlichen Zielordner.
Normaler Sessionbefehl und gemeinsamer Dateiworker halten Profil/Archiv sowie eine
exklusive Bestandssperre bis zum tatsächlichen Ende. Prüfung, wiederhergestellte
Belege, verifizierte Segmente, unbestätigte Reste und Hinweise werden getrennt von
der Aufnahmevollständigkeit angezeigt. Abbruch wartet I/O ab; bereits bestätigte
Reparaturen bleiben bestehen. Kein neuer Aufnahmeabschluss oder Löschfreigabe.

355 Core-Tests bestanden, zwei ignoriert. Zehn frische synthetische Prozessabbrüche
mit20 normalen Slint-Prozessabschlüssen: normale Reparatur-/Exportcallbacks,
Wiederholung und erneute Öffnung mit gespeicherter Archivwahl geprüft. Sechs
Kandidaten repariert; alle zehn vorher bestätigten Segmente bleiben bytegleich.
Unfertige, beschädigte und kollidierende Dateien bleiben erhalten und unbestätigt.
Vollständige Kopien der unterbrochenen Testablagen vor Reparatur gesichert.
Ein anfänglicher Example-Buildfehler durch einen bisherigen absoluten Screen-Import
korrigiert; normale Produkt- und UI-Testbuilds bestehen. Normale Produkt-EXE gebaut,
nicht gestartet. Kein realer Sensor/Screen/Audio, Netzwerk/RTC, OS-Suspend oder
physischer Plattformnachweis. Details in docs/verification.md Abschnitt184 und
work/task155-native-archive-repair-verification.json. Gesamt weiter Todo.


## macOS-Audioinventar (08.11.2026, turn191)

Der normale Geräte-Worker liest unter macOS jetzt CoreAudio-Audioobjekte, UIDs,
Ein-/Ausgänge, Systemstandard und ein begrenzt darstellbares aktuelles virtuelles
Streamformat. Keine Quelle, Ausgabe, Route oder Systemfreigabe wird gestartet.
Die Oberfläche und die Callbacks lassen Mikrofonfreigaben dort erst zu, wenn
ein Captureadapter vorhanden ist. Kamera, Capture, Wiedergabe, Lifecycle und
native Ordnerdialoge bleiben offen. Die bisher Windows-spezifischen gemeinsamen
Inventarzeilen heißen nun „Systemstandard“ und „Gemeldetes Audioformat“.

15 gezielte Geräteprüfungen bestanden auf Windows, darunter zehn neue Tests
der synthetischen HAL-/CoreFoundation-Grenze und die vorhandenen Worker-Joins.
Normaler Windows-Client und metadata-only Probetreiber frisch gebaut; beide
Cargo-Befehle Exit0. Nicht gestartete SDK-/Mac-ABI- und Hardwaretests sind kein
Mac-Nachweis. Der neue Mac-Prüfweg und die genauen Grenzen stehen in
[macos-audio-devices.md](macos-audio-devices.md). Keine Manifest-/Lockänderung,
kein neues APK oder Android-/Apple-Build. Frühere APKs enthalten diese neuen
gemeinsamen UI-/Geräteänderungen noch nicht.

Die Nachprüfung ergänzte nach dem ersten erfolgreichen Lauf mit 14 Tests eine
weitere CF-Besitzgrenze: Ein bei erfolgreichem HAL-Textzugriff zurückgegebenes
Objekt wird jetzt auch vor der Prüfung seiner gemeldeten Eigenschaftsgröße
übernommen und freigegeben. Der zusätzliche Test prüft falsche Größen und
einen Nullzeiger. Der zweite eingefrorene Stand ist a2; beide ersten Logs und
Quellkopien bleiben erhalten.


## macOS-Ordnerwahl (08.11.2026, turn192)

Ein AppKit-Quelladapter ist jetzt am normalen FolderPicker für Originalablage
und Exportziel angebunden. App-modaler NSOpenPanel auf dem Hauptthread,
gehaltener Slint-/NSWindow-/Panelbesitz, genau ein vorhandener Ordner und
verlustfreie Pfadprüfung. Ein gemeinsamer Guard verhindert verschachtelte
Auswahlaufrufe und verwirft späte Ergebnisse/Fehler nach Shutdown. Die normale
Windows-Dialoganbindung bleibt erhalten. Solange dauerhafte Sandbox-Bookmarks
fehlen, wird ein wahrer oder unklarer App-Sandboxstatus vor Panelerzeugung
abgewiesen. Kein Sandbox-, Signierungs- oder Systemfreigabenwechsel.

Acht neue synthetische Dialog-/Mac-Regelprüfungen und 15 Geräteprüfungen
bestanden auf ENVY; normaler Windows-Client/Probetreiber gebaut, nicht gestartet.
Der AppKit-/Security-Adapter selbst ist unter Windows ausgeschlossen und damit
noch nicht kompiliert/getestet. Der Mac-SDK-Prüfweg umfasst nun auch den neuen
Objective-C-Vertrag und beide Testfilter. Vier direkte Mac-Abhängigkeiten
verwenden ausschließlich bereits gesperrte Versionen; alle 721 Paketidentitäten
und Prüfsummen erhalten. [Details](macos-folder-picker.md).


## macOS-Systemschlaf und Aufwachen (08.11.2026, turn193)

Der vorhandene Desktop-Monitor besitzt jetzt einen NSWorkspace-Quelladapter für
willSleep/didWake. Zwei Observer mit genauer Sender-/Namensauswahl, besessene
Blocks/Tokens und Abmeldesperre; bereits zugelassene Callbacks halten nur ihr
altes Rust-Signal am Leben. Kein neuer Worker/Timer und keine Medien-/Dateiarbeit
im Callback. Der bestehende Kern schließt Raum und Medien und verlangt nach
Aufwachen eine bewusste Bestätigung; Fokus-/Bildschirmwechsel zählen hier nicht.

13 gezielte Monitor-/Kernprüfungen und normaler Windows-Build bestanden,
Client nicht gestartet. Die AppKit-Anbindung selbst ist unter Windows ausgeschlossen;
echter Mac-Compiler-/SDK-/Notification-/Schlafnachweis fehlt. Ein direkter
block2-Rootverweis nutzt die vorhandene Version 0.6.2; sämtliche Paketversionen
und Prüfsummen erhalten. [Vertrag, Besitz und Grenzen](macos-system-lifecycle.md).


## macOS-Mikrofonprüfung und Entwicklungsbundle (08.11.2026, turn194)

Normaler Mac-Start und „Geräte anzeigen“ lesen jetzt den aktuellen TCC-Status
und prüfen den typisierten, begrenzten Mikrofon-Nutzungshinweis im Hauptbundle.
Keine Freigabeanfrage oder Geräteöffnung. Der Android-Anfrageknopf wird auf Mac
ausgeblendet; die Mac-Mikrofonauswahl bleibt bis zum fehlenden Capture-Provider
gesperrt. Ein berechtigter Status bestätigt weder Capture noch Entitlements.

Neuer lokaler Mac-Buildweg erzeugt aus dem tatsächlichen normalen Cargo-Artefakt
ein frisches LocalTake.app mit Nutzungshinweis, prüft nativen Mach-O-Header und
Architektur, lintet das Plist auf Mac und erhält alte Ausgaben. Keine explizite
Signierung/Installation/Start. 18 native und sechs kleine Bundle-Fixturetests sowie
normaler Windows-Build bestanden; kein tatsächlicher Mac-/Bundle-/TCC-Nachweis.
Cargo.lock unverändert. [Umfang und Grenzen](macos-microphone-preflight.md).


## Mac-Audioeingang: Paketübergabe (08.11.2026, turn195)

Ein konkreter AudioQueue-Paketpfad prüft jetzt SDK-Puffer/Streamformat, kopiert
PCM in acht feste Blöcke, konvertiert echte Hostticks und führt Pakete den
bestehenden Live-/Original-Timelines zu. Keine Aufnahmezeit aus Callbackankunft,
keine stillen Verluste/Überschreibungen bei Überlast. Fehler schließen Live oder
markieren den Originaltake unvollständig; gültige Präfixe bleiben erhalten.

Final 13 neue Übergabeprüfungen plus 9 gemeinsame Timelinefälle bestanden. Ein
synthetischer 480-Frame-WAV-Präfix und wirklicher Source-Threadjoin wurden
geprüft. Erster Stand 20 Tests/Windows-Build erfolgreich, finaler Stand 22 Tests
plus Windows-Build erfolgreich. Die zusätzlichen finalen Fälle verhindern
ungeprüftes Streamformat sowie Rate-/Kanalmismatch. Kein echter AudioQueue- oder
Mac-Buildnachweis. Äußere Queue-/Geräte-/Berechtigungs-/Stop-Anbindung und
UI-Aktivierung fehlen weiter. [Details](macos-audio-input.md).


## Mac-Audioeingang: Queue- und Source-Besitz (turn196)

Der Paketpfad besitzt jetzt einen konkreten äußeren AudioQueue-Adapter: eigener
serieller Dispatch-Executor, kopierter Block, gehaltene UID, drei native Puffer,
exakter ASBD-Abgleich und gemessener mach-/Instant-Bracket im Mac-Quellcode. Der
gemeinsame Source/Control-Worker wartet auf expliziten/synchronisierten Start und
führt Live- oder Originalpakete zu; bei aktivem Capture begrenzter 10-ms-Wait,
Timeout nach 2 s ohne Pakete. Schließen sperrt zuerst Pakete, wartet auf früheren
Callbackcode und stoppt/entsorgt vom Sourcebesitzer. Fehlgeschlagenes Dispose
hält Besitz und einen begrenzenden Slot; kein falscher nativer Joinerfolg.

Final 23 synthetische Mac-Pfadfälle plus 9 gemeinsame Timelinefälle bestanden;
normaler Windows-Client gebaut, nicht gestartet. Erster Lauf 22/23, danach nur
falsche Prüferwartung zum korrekt getrennten Kanal berichtigt. Native Mac-FFI
ist auf Windows ausgeschlossen. Kein Mac-Build-/SDK-/Queue-/Hardwarebeleg.
UID-Rücklese/Fallback, Hot-plug und expliziter TCC-/Entitlementbesitz fehlen vor
Freischaltung; normale Fabriken und Auswahl bleiben gesperrt. Ein CF-Resultat
wird nicht geraten freigegeben. [Details](macos-audio-input.md).


## Mac-Mikrofonfreigabe: expliziter Besitzer (09.11.2026, turn197)

Die Mac-Oberfläche besitzt jetzt eine explizite AVFoundation-Anfrage mit genau
einem laufenden Versuch und höchstens einem wartenden Slint-Update. Nur ein
Klick bei NotDetermined und gültiger Bundle-/Security-Policy fragt an; Callback
liest keine UI, sondern stößt eine frische Statusprüfung an. Kein automatischer
Geräte-, Queue-, Live- oder Takestart. Fensterende, Eventloop-Ende und Drop
sperren späte Ergebnisse; keine behauptete Abbruch-/Joinfunktion für macOS'
Systemdialog. Der Block hält seinen Rust-Zustand selbst.

App Sandbox benötigt das Mikrofon-Entitlement, Hardened Runtime das getrennte
Audio-Input-Entitlement; unbekannte notwendige Fakten sperren die Frage. Die
Security-Lesehilfe des Pickers ist gemeinsam genutzt, ihre CF-Besitzlogik
erhalten. Validierte aktuelle Codeidentität und typisierte Signaturflags
verhindern eine aus fehlenden Daten erfundene Plain-Runtime-Freigabe. Kein
Signierungs- oder Entitlementwechsel.

42 gezielte Tests und normaler Windows-Build bestanden, Anwendung nicht
gestartet. Generische Slint-Anbindung wird unter Windows typgeprüft; tatsächliche
Mac-API-/Dialog-/Policy-/SDK-Prüfung fehlt. Capture bleibt bis Quellenfreigabe,
Gerätebindung/No-Fallback/Hot-plug und echtem Mac-Nachweis gesperrt. Android
behält den Standardtext; geteilter Slint-Knopf ist während Geräteabfragen
gesperrt. Kein neues APK. [Details](macos-microphone-consent.md).


## Mac-Quellenzugriff: Prepare, Start und Entzug (09.11.2026, turn198)

Der private AudioQueue-Eingang nutzt jetzt dieselbe Bundle-/Security-Policy wie
die Berechtigungs-UI vor Vorbereitung und explizitem Start. Nach langsamen
Policyabfragen wird nochmals auf Schließen geprüft; nach geplanter Takewartezeit
wird frisch geprüft. Kein Quellenpfad fordert Berechtigung an. Während Capture
liest nur der vorhandene Source-Thread den aktuellen AVFoundation-Status mit
mindestens 250 ms Abstand ab Ende der letzten Statusabfrage. Keine volle
Signatur-/Dateisystemprüfung im 10-ms-Loop und kein neuer Pollingthread.

Entzug sperrt Paketannahme, dann folgen bestehender Executor-Drain, Stop und
Dispose. Kein nachträglicher Paketdrain und kein automatischer Neustart nach
Regrant. Disposefehler behalten ihren Vorrang und den einzelnen Registrierungsslot.
Live schließt; der WAV-Worker behält den akzeptierten Präfix unvollständig.
OS-Prozessende kann diese Bereinigung verhindern; keine harte Zeitgarantie.

59 gezielte Fälle und normaler Windows-Build bestanden, Anwendung nicht gestartet.
Erster Stand mit 58 Fällen und Build erhalten; nach Review zwei Randfälle
ergänzt und ein Regressionstest hinzugefügt. Beide vollständigen Wrapper und acht
Cargo-Befehle Exit0, kein fehlgeschlagener Cargo-/Testlauf. Mac-FFI bleibt auf ENVY
Cfg-ausgeschlossen. Gewählte UID/No-Fallback, Hot-plug/Formatwechsel, bestätigte
Live-/Originalübergabe des Slots und echter Mac-Nachweis bleiben vor Aktivierung
offen; normale Factory und Geräteauswahl gesperrt.
[Details](macos-source-access.md).


## Mac-AudioQueue: UID-/Formatrückgabe (09.11.2026, turn199)

Der private Eingang vergleicht jetzt die tatsächliche CurrentDevice-UID und das
Anwendungs-ASBD nach Bind, vor/nach Start und im vorhandenen begrenzten
Source-Statuszyklus. Während Capture muss zusätzlich IsRunning ungleich null
sein. Kein Defaultgerät, Ersatz-UID, automatischer Wiederanlauf oder neuer
Callback/Pollingthread. Fehler sperrt Paketannahme vor Stop/Dispose; ein Tail
läuft danach nicht in die Timeline.

Apple dokumentiert ausdrücklich die eigene CF-Referenz trotz Get-Funktionsname.
Der Reader übernimmt sie vor Status-/Größen-/Typ-/Längenprüfung und gibt sie auf
allen Wegen frei. Maximal 4096 UTF-16-Einheiten, 8192 erwartete UID-Bytes und
8192-Byte-Vergleichspuffer, keine neue Rust-Allokation pro Prüfung; nativer
CF-Aufwand ungemessen. Getter-Output und gehaltener Setter-UID sind getrennte
Referenzen. UID bleibt aus Fehlern/Serialisierung heraus.

52 gezielte Fälle und normaler Windows-Build bestanden. Native Mac-Bindings und
SDK-Fixture bleiben auf ENVY Cfg-ausgeschlossen beziehungsweise unausgeführt.
Getrennte Statusbeobachtungen beweisen keine atomare Route, sofortiges Hot-plug
oder null Fallbacksamples zwischen Prüfungen; Hardwareformatänderung bei gleichem
Anwendungs-ASBD bleibt nicht unabhängig beobachtet. Normale Mac-Factory/Selektion
bleibt bis passender Routenstrategie, bestätigter Live-/Originalübergabe und echtem
Mac-Nachweis gesperrt. [Details](macos-audio-route.md).


## Mikrofonübergabe und unbestätigte Freigabe (09.11.2026, turn200)

Der gemeinsame Raumcontroller behält jetzt ein typisiertes Audio-Freigabeproblem
auch nach tatsächlichem Source-Join. Ein Mac-AudioQueueDispose-Fehler bleibt mit
Operation und Statuscode sichtbar; auch ein mehrdeutiger Thread-/Joinfehler sperrt
vorsorglich weitere Mikrofonstarts in diesem Raum. Die bereits quarantänisierte
native Registrierung und ihr Prozess-Permit werden nicht erneut benutzt.

Live → Original wartet weiterhin auf die tatsächlichen Idle-Source-/Encoder-Joins
und lehnt Prepare danach ohne Original-Factory, Writer oder neue Take-Dateien ab,
wenn Freigabe unbestätigt ist. Original → Live überträgt denselben Fehler vor
einem neuen Live-Start. Quellenwechsel, Pause/Fortsetzen, neue Consent-Revision und
erneutes Prepare löschen ihn nicht. Ein voriger Aufnahmefehler verdeckt die
Freigabeursache nicht; erneutes Prepare derselben Aufnahme bewahrt deren Status
und gesicherte Completion-Datei. Bestätigt beendete gewöhnliche Aufnahmefehler
behalten den expliziten Wiederholungsweg.

66 gezielte synthetische Fälle und normaler Windows-Build bestanden; sieben neue
Fälle mit tatsächlichen Source-Threads, gehaltenen Joins, Raumcontroller und
isolierten Testarchiven. Erster Versuch: zwei Test-Fixture-Compilerfehler, noch
kein Test/neues Unitbinary. Nur die beiden falschen unwrap-Aufrufe korrigiert;
zweiter eingefrorener Stand erfolgreich. Mac-Bindings, echte Gerätefreigabe und
Route/Hot-plug-Fenster bleiben offen; normale Mac-Factory/Selektion bleibt gesperrt.
[Verhalten und Nachweisgrenzen](native-audio-handoff.md).


## Mac-AudioQueue: gemeldete Routenänderungen behalten (09.11.2026, turn201)

Der vorbereitete Mac-Eingang beobachtet jetzt CurrentDevice und StreamDescription
über Queue-Propertylistener. Ein gemeldeter Wechsel bleibt Fehler, auch wenn der
nächste Getter wieder dieselben Werte liest. Keine Defaultquelle, automatischer
Neustart oder zusätzliche Queue. Laufendes IsRunning bleibt im bisherigen
Statuszyklus, damit normale Start-/Stopmeldungen keinen Wechsel vortäuschen.

Der Propertycallback erhält keine Rust-Objektadresse. Eine begrenzte, nie
wiederverwendete Generationskennung als undurchsichtige Nutzlast adressiert einen
festen Prozessslot mit drei Atomikworten. Nur Kennung, Queueadresse und Property
prüfen und einen Fehler setzen; keine Allokation, Sperre, APIabfrage oder
Dispatcharbeit. Verspätete Meldungen treffen auch bei wiederverwendeter Queueadresse
keinen neuen Versuch. Das bestehende native Permit und Dispose-/Quarantänebesitz
bleiben unabhängig bestehen. Remove wird nicht als Callback-Join benutzt.

Eingang und Zustellung prüfen den Zustand vor Zugriffen und je Paket; vorhandene
Shutdown-Sperren ignorieren späte Eingangsversuche. Ein früherer Wechsel überlebt
Stop/Close und wird nach Dispose vor dem letzten Tail berücksichtigt. Gemeldeter
Wechsel mit Rückkehr verwirft den zweiten kopierten Puffer, gesicherte480 Frames/
1976 WAV-Bytes bleiben unvollständig. 76 gezielte Fälle und normaler Windows-Build
bestanden; zehn neue/66 erhaltene Fälle. Mac-FFI/SDK/Hardware weiter ungeprüft;
normale Mac-Factory/Selektion gesperrt. Benachrichtigungen und Samplezuordnung sind
nicht atomar; keine Null-Fallback-/Sofort-Hot-plug-Garantie. [Details](macos-audio-route.md).


## Mac-Raumaudioausgabe (09.11.2026, turn202)

Der vorhandene Ausgabeschalter und Wiedergabearbeiter unterstützen jetzt den Mac-AudioQueue-Backendpfad. Neue Räume bleiben stumm; erst ausdrückliches Einschalten erzeugt die Queue. Drei feste20-ms-Puffer,48-kHz-Float32-Stereo aus identisch verdoppeltem Mono,23040 PCM-Bytes. Callback gibt nur bekannte Pufferindizes zurück; Kopie/Opus/Mischen bleiben beim vorhandenen Arbeiter. Routenmeldung beendet den Versuch, unsicheres Dispose hält Registrierung und separates Ausgabe-Permit ohne Retry. Keine neue Aufnahme, Datei oder Netzwerkablage.

Final104 gezielte Fälle bestanden:51Wiedergabe einschließlich13neuer Mac-Adapterfälle und53erhaltene Mac-Eingangsfälle. Windows-Build erfolgreich,nicht gestartet. Konkrete Mac-FFI/SDK/Routing/Lautsprecher weiter ungebaut/ungeprüft; keine erfundene hörbare Position oder Latenz. Eingangs-Factory bleibt gesperrt. [Verhalten und Grenzen](macos-audio-output.md).

## macOS VideoToolbox — Task155 turn203

Der vorhandene Videoencoder, Take-Owner und Live-Worker wählen auf Mac den schmalen H.264-Adapter. NV12, exakte Zeitbasis, besitzender asynchroner Ausgabeblock und bestehender MP4-Pfad sind synthetisch geprüft; 50 Fälle bestanden, ein bestehender Replayfall bleibt ignoriert. Konkrete Mac-SDK-/Block-/Hardwarepfade bleiben unkompiliert. Kamera-/Mikrofonfactory und Auswahl bleiben gesperrt. Siehe [Mac-Videoencoder](macos-video-encoder.md).

## macOS VideoToolbox-Empfang — Task155 turn204

Der vorhandene Decoder-Owner und die Slint-Empfangsanzeige wählen auf Mac den VideoToolbox-Adapter für Kamera und Bildschirm. Bestehende SPS-/AVC-Prüfung, Zeitzuordnung, Empfangssteuerung und RGB-Konvertierung bleiben der gemeinsame Pfad. Empfang startet wie bisher auf Windows aktiviert; dies öffnet keine Aufnahmefactory und keine Lautsprecherfreigabe. 55 ausgewählte Fälle bestanden, ein vorhandener Fenstertest ignoriert; konkrete Mac-SDK-/Hardwarepfade bleiben unkompiliert. Siehe [Mac-Videoempfang](macos-video-decoder.md).

## Android MediaCodec-Empfang — Task155 turn205

Der bestehende Kamera-/Bildschirmempfang und die Slint-Bindung wählen auf Android den synchronen MediaCodec-/JNI-Adapter. Mac und Android teilen bisherige SPS-/AVC- und Thumbnaillogik. Ausgabe wird über die tatsächlich zurückgegebene Kennung zugeordnet; der bestehende Worker sieht nur bei ausstehenden Bildern begrenzt nach,auch ohne weitere Eingabe. ARM64-Rust-/JNI-Bibliothek und Produkt-Java gegen vorhandenes SDK gebaut,keine App-/MediaCodec-/Geräteausführung und keine neue APK. Siehe [Android-Videoempfang](android-video-decoder.md).

## Android-Screen-Bildübergang — Task155 turn206

Der Android-Client enthält den begrenzten RGBA-Image-/JNI-Adapter mit Ausschnitt-, sRGB-, Alpha- und monotoner Quellzeitprüfung. Bildschirmfreigabe, MediaProjection-Besitzer und Raumzeitanbindung bleiben offen; die UI-Verfügbarkeit wurde nicht eingeschaltet. 21 ausgewählte Rustfälle bestanden, davon 13 neue. Windows-Client und ARM64-Bibliothek gebaut; keine Android-Ausführung. Siehe [Android-Screen-Bilder](android-screen-frames.md).

## Android-MediaProjection-Besitzer — Task155 turn207

Explizite Activity-Freigabe, nicht exportierter Vordergrunddienst und Java-/Rust-Besitzer mit einem virtuellen Bildschirm und einem ausgeliehenen Image sind umgesetzt. Pause/Fortsetzung bleiben auf demselben nativen Worker. Die gemeinsame Source-/Recorder-/Live-Anbindung sowie Quellzeit- und Originalfarbvertrag bleiben offen; die Bildschirm-UI bleibt gesperrt. 21 erhaltene Rustfälle und 22 Java-Zustandsgruppen bestanden. SDK-/ARM64-Quellen geprüft, keine Android-Ausführung. Siehe [Android-Projektionsbesitzer](android-projection.md).

Android-Screen, turn208: dauerhafter Besitzer über Verbraucherpausen, genaue Activity-/Freigabetoken und getrennte Pause-/SDK-/Thread-Nachweise implementiert. 37 Rustfälle,24 Java-Zustandsgruppen und eine SDK-Konstantengruppe bestanden. A2-Fixture-Compilerfehler erhalten, A3 Java-only korrigiert. Gemeinsame Anbindung, Quellzeit/Farbvertrag und reale Android-Abnahme bleiben offen. [Details](android-projection-owner.md); Bericht work/task155-android-projection-owner-verification.json.

Android-Screen, turn209: explizite Slint-Auswahl und lokale5fps-Vorschau an den dauerhaften Besitzer gebunden. Activity-/Dialog-/Dienstabschluss und echte native/session Joins getrennt; konkreten NativeActivity/Dienst-Wartezyklus korrigiert. 51 Rustfälle,30 Java-Zustandsgruppen plus SDK-Konstanten bestanden; normaler Windows-Client und ARM64-Bibliothek neu gebaut, nicht gestartet. Originale/Live und reale Geräteabnahme bleiben offen. [Details](android-screen-preview.md); Bericht work/task155-android-screen-preview-verification.json.

Android-Screen, turn 210: feste Hochformatvorschau bis 2160×3840 ergänzt; unveränderte Pixel-/Zeilen-/Plane-/Ausgabebudgets. Quelle und rohe Zeit bleiben unverändert; Drehung beendet die Auswahl. 39 Rustfälle, 32 Produktions-Java-Zustandsgruppen und SDK-Konstanten bestanden. Windows-/ARM64-Build und 22 SDK-Javaquellen erfolgreich; keine Android-Ausführung, Paketierung oder Anhänge. [Details](android-screen-portrait.md); Bericht work/task155-android-screen-portrait-verification.json.

Mac-Kamerametadaten, turn 211: AVFoundation-Discovery im vorhandenen Geräte-Worker ergänzt, höchstens 128 Einträge und 4096 UTF-16-Einheiten je Kennung/Name. Keine Capture-/Berechtigungsanfrage und keine freigeschaltete Kamerafactory. 28 Gerätefälle bestanden, 13 neu; Windows-Client/Probe gebaut, nicht gestartet. A1-Modulpfadfehler erhalten, A2 nur drei Pfadattribute korrigiert. Apple-SDK-Fixture vorbereitet, kein Mac-Build. [Details](macos-camera-inventory.md); Bericht work/task155-macos-camera-inventory-verification.json.

macOS-Freigaben, turn 212: ausdrückliche Kameraaktion im bestehenden Slint-Pfad, eigener AVFoundation-Medientyp/Zweck/Entitlement und gemeinsamer Anfragebesitzer über UI-Schließen hinaus. 33 Rustfälle (14 neu,19 erhalten) und 6 synthetische Bundletests bestanden; Windows-Client und ARM64-Bibliothek gebaut, nicht gestartet. A1-E0599 erhalten; A2 entfernt nur eine überflüssige Rückrufbindung. Kein Mac-/SDK-/Dialognachweis, Kamerafactory bleibt gesperrt. [Details](macos-camera-permission.md); Bericht work/task155-macos-camera-permission-verification.json.

Mac-Kamerabesitzer, turn 213: privater AVFoundation-Input/Session/Delegate mit genauem UID-/Formatvertrag, drei eigenen NV12-Puffern, rohen rationalen PTS und Stop/Drain/Join-Autorität implementiert. 18 neue synthetische Rustfälle bestanden; Windows-Client gebaut, nicht gestartet. Native Apple-Anbindung/SDK-Fixture ungeprüft; normale Kamera-/Original-/Livefactory bleibt gesperrt. [Details](macos-camera-owner.md); Bericht work/task155-macos-camera-owner-verification.json.

Mac-Kamerafarbe, turn 214: tatsächlicher Pixelcallback übernimmt begrenzte typisierte CoreVideo-Farbtags zusammen mit eigenen NV12-Bytes und rohen PTS. Keine Farbannahme oder eigene Konvertierung; fehlende Angaben bleiben Unknown. 26 ausgewählte Rustfälle bestanden (8 neu, 18 erhalten); Windows-Client gebaut, nicht gestartet. Apple-Anbindung/SDK-Fixture ungeprüft; Factory/Original/Live bleiben gesperrt. [Details](macos-camera-color.md); Bericht work/task155-macos-camera-color-verification.json.

Mac-Kamerauhr, turn 215: tatsächliche gehaltene Session-/Host-Uhren und SDK-Anker/Rate im privaten Callback angebunden; rationale PTS bleiben zusammen mit lokalen Projektionsgrenzen, Farbe und Pixeln erhalten. 38 ausgewählte Rustfälle bestanden (12 neu, 26 erhalten). Ein A1-Laufzeitfehler führte zu expliziten Produktions-Reihenfolgevergleichen; A2-Tests unverändert und bestanden. Windows-Build erfolgreich, nicht gestartet. Apple-SDK ungeprüft; Source/Control und normale Factory/Original/Live weiter gesperrt. [Details](macos-camera-clock.md); Bericht work/task155-macos-camera-clock-verification.json.

Mac-Kamera-Source, turn 216: privater tatsächlicher Source/Control/Observer-Livepfad mit getrenntem Prepare/Start, Ereigniswachen, Zeit-/Format-/709-Farbgate und realem Stop/Join implementiert. 54 ausgewählte Rustfälle bestanden (16 neu, 38 erhalten). Windows-Build erfolgreich, nicht gestartet. Native Apple-Anbindung ungeprüft; normale Factory/UI und Originalaufnahme gesperrt. [Details](macos-camera-source.md); Bericht work/task155-macos-camera-source-verification.json.

Mac-Kamera-Originalpfad, turn 217: private geordnete Source/Control/Input-/Worker-Anbindung mit drei Bildpuffern, terminalem SDK-/Pufferverlust, Stop-/Join-Schranke und rationalen Aufnahmefakten im AVC-SEI implementiert. 94 ausgewählte Rustfälle bestanden, ein früherer Replay-Test ignoriert; Windows-Build erfolgreich, nicht gestartet. Apple-SDK und echter Codec ungeprüft, normale Factory/UI und MediaTake-Auswahl gesperrt. [Details](macos-camera-original.md); Bericht work/task155-macos-camera-original-verification.json.


Mac-Kamera verwaltet, turn 218: ausdrückliche private MediaRecorder-/MediaTake-Route mit markierten Metadaten/Worker und tatsächlicher Source angebunden. 129 ausgewählte Rustfälle bestanden, acht vorhandene freizugebende Runner ignoriert; neun neue Fälle einschließlich bytegleichem Original/Export und erneutem Öffnen. Windows-Client und ARM64-Bibliothek gebaut, nicht gestartet. A1-Fixturefehler und ARM64-Importfehler vor Korrekturen erhalten. Apple-SDK/Kamera/VideoToolbox ungeprüft; normale Factory/UI gesperrt. [Details](macos-camera-managed.md); Bericht work/task155-macos-camera-managed-verification.json.


## TASK-0155 – macOS-Systempicker (Fortsetzung 219)

[Privater Systempicker und Filterbesitz](macos-screen-picker.md) implementiert; 15 neue und 34 bestehende Berechtigungs-/Securitytests sowie Windows-Normalbuild bestanden. Mac-14+-API zur Laufzeit geladen, bisheriges Clientminimum 12.0 erhalten. Eine Auswahl pro Vorgang, gehaltene Session/Filter und maximal 64 permanente Observer-Wachen pro Prozess; noch kein SCStream, keine normale UI oder reale Apple-Ausführung. Nächster Schritt: privater Streambesitzer mit tatsächlichem Stop/Drain; bei Mac-Zugang zuerst das ergänzte SDK-Prüfskript. Fragen #261/#264 offen, Gesamtauftrag weiter Todo. Belege: work/task155-macos-screen-picker-verification.json.


## TASK-0155 – macOS-Bildschirmstream (Fortsetzung 220)

[Privater ScreenCaptureKit-Besitzer](macos-screen-stream.md) implementiert: gewählte Picker-Session bis tatsächlichem Stop/Entfernen/Queue-Fence/Callback-Drain gehalten; drei besitzende BGRA-Previewpuffer mit rohen SDK-Zeiten und beobachteter Farbe. 27 neue und 49 bestehende Rustfälle sowie Windows-Normalbuild bestanden. A1/A2 mit tatsächlichen Binaries und Quellen erhalten; keine Compiler-/Testfehler. Noch keine qualifizierte Raumzeit, Source/Control, Original-/Live-/UI-Anbindung oder reale Apple-Ausführung. Nächster Schritt: Stream-Uhrprojektion und Farb-/Formatvertrag; bei Mac-Zugang zuerst ergänztes SDK-Prüfskript. Fragen #261/#264 offen, Gesamtauftrag Todo. Bericht: work/task155-macos-screen-stream-verification.json.


## TASK-0155 – macOS-Stream-Uhr (Fortsetzung 221)

[Private Stream-Uhrprojektion](macos-screen-clock.md) implementiert: tatsächliche gehaltene SDK-Uhren erst nach Start binden, expliziter gemeinsamer Ursprung, unveränderte rationale Kamera-Arithmetik wiederverwendet; Zeitintervall/Raw-Metadaten und Pixel im selben besitzenden Record. 25 neue und 54 bestehende Rustfälle sowie Windows-Normalbuild bestanden. Konkretes Apple-Rust/SDK weiterhin unkompiliert; keine echte Zeitgenauigkeits- oder Originalaufnahmegarantie. Nächster Schritt: begrenzter Farb-/Formatvertrag und private Source/Control; bei Mac-Zugang zuerst bestehendes SDK-Prüfskript. Fragen #261/#264 offen, Gesamtauftrag Todo. Bericht: work/task155-macos-screen-clock-verification.json.


## TASK-0155 – macOS-Screen-Farbe (Fortsetzung 222)

[Privater Live-Farbübergang](macos-screen-color.md) implementiert: vorhandenen Windows-Rechenkern gemeinsam eingebunden, beobachtetes sRGB/opaque BGRA8 tatsächlich zu BT.709/NV12 umgerechnet; genau ein wiederverwendeter Ausgabepuffer, qualifizierte Bildzeit und Poolbindung, Center-Chroma ausdrücklich ausgewiesen. 20 neue und 111 bestehende Fälle bestanden, ein geschützter Dateikorpus-Schreiber ignoriert; Windows-Normalbuild bestanden, beide tatsächlichen neuen Binärdateien gesichert. Mac-SDK weiterhin ungeprüft; Source/Control und durchgehender Encoder-Chroma-Vertrag noch offen. Fragen #261/#264 offen, Gesamtauftrag Todo. Bericht: work/task155-macos-screen-color-verification.json.


## TASK-0155 – macOS-Screen-Source (Fortsetzung 223)

[Private Source/Control](macos-screen-source.md) implementiert: SDK/Selection bleiben auf main, ein Rust-Worker nutzt denselben Ursprung und den vorhandenen Farbkonverter; vollständiger typisierter Sink statt verlorener Chroma-Fakten. Ended verlangt tatsächliche native Feldfreigabe und Worker-Join außerhalb von main; statische Bildlücken erzeugen keine Bilder oder Timeoutfehler. 23 neue plus 87 bestehende Fälle bestanden, 690 inventarisiert, Windows-Normalbuild erfolgreich. Zwei frühe Compilerfehler samt Quellen/Logs erhalten; A3 erfolgreich, Warnungen 12/3 unverändert. Apple-SDK weiterhin ungeprüft; nächste Arbeit ist der vollständige Codec-Farb-/Chroma-Vertrag und anschließende private Main-/UI-Anbindung. Fragen #261/#264 offen, Gesamtauftrag Todo. Bericht: work/task155-macos-screen-source-verification.json.


## TASK-0155 – macOS-Screen-Codec (Fortsetzung 224)

[Private typisierte Encodergrenze](macos-screen-codec.md) implementiert: vollständiges konvertiertes LiveFrame, explizite Live-Zeit, CoreVideo-Center samt709-Attachments zurückgelesen und tatsächliches SPS bei Probe/jeder Ausgabe streng bestätigt. Keine Mac-SPS-Reparatur, keine Source-/Raum-/Original-/UI-Aktivierung. 16 neue plus 136 bisherige Fälle bestanden, 706 inventarisiert; Windows-Normalbuild erfolgreich. A1-Modulpfadfehler samt Quellen/Logs erhalten, A2 erfolgreich; Warnungen 12/12/3 unverändert. Apple-SDK und reale VT-/Dekodierausgabe ungeprüft; nächste Arbeit ist der private Live-Encoderbesitzer mit vollständigem Farb-/Chroma- und Zeitvertrag. Fragen #261/#264 offen, Gesamtauftrag Todo. Bericht: work/task155-macos-screen-codec-verification.json.


## TASK-0155 – macOS-Screen-Livebesitzer (Fortsetzung 225)

[Privater typisierter Livebesitzer](macos-screen-live.md) implementiert: drei wiederverwendete qualifizierte NV12-Kopien, eigener nicht sendbarer Codec auf einem Thread, explizite Capture-/Haltezeit und begrenzter Epoch-Neustart. Revisions- und quellgebundener Stop; echte Kernzurückweisung ist terminal. Tatsächliche Codec-Zerstörung/Join außerhalb des Aufrufers nötig. 23 neue plus 152 bisherige Fälle bestanden, 729 inventarisiert; Windows-Normalbuild erfolgreich. A1 zehn Fixturefehler, A2 erfolgreich und gesichert, A3 Paketgrenze plus ein Timeout, A4 erste statische Zulassung korrigiert; alle Quellen/Logs/tatsächlichen Binaries erhalten. Warnungen 12/12/3 unverändert. Apple-SDK und reale Ausgabe ungeprüft; gemeinsame Hauptthread-Steuerung und normale UI noch offen. Fragen #261/#264 offen, Gesamtauftrag Todo. Bericht: work/task155-macos-screen-live-verification.json.


## TASK-0155 – private Mac-Screen-Steuerung (Fortsetzung 226)

[Gemeinsame Source-/Codec-Lebensdauer](macos-screen-session.md) implementiert: gleicher ausdrücklicher Ursprung/Profil, expliziter Start, gemeinsamer Stop bei asynchronem Fehler oder Freigabewechsel, tatsächlicher Main-Fortschritt und Gesamtabschluss erst nach SDK-/Selection-Freigabe sowie beiden echten Joins. Getrennte Fehler bleiben sichtbar; veraltetes Handle schließt keinen Ersatzpublisher. 18 neue plus175 bisherige Fälle bestanden,747 inventarisiert; Windows-Normalbuild erfolgreich ohne Start. Vier Modul-/Testbrückendeklarationen plus drei neue Dateien,833 frühere Eingaben exakt und frühere Körper erhalten. Mac-SDK und reale Geräte ungeprüft; private Picker-Steuerung/normale UI offen. Fragen #261/#264 offen, Gesamtauftrag Todo. Bericht: work/task155-macos-screen-session-verification.json.


## TASK-0155 – private Mac-Picker-Steuerung (Fortsetzung 227)

[Bestehender Picker mit Session verbunden](macos-screen-controller.md): ausdrückliche UUID-Anforderung/Abbruch, exakte Freigaberevision und Auswahlart; höchstens eine Auswahl/Session plus neuesten Ersatzwunsch. Closing/Retained oder blockierte Zerstörung verhindern Ersatz bis zur tatsächlichen SDK-/Selection-Freigabe und beiden Joins. Alte IDs/Ergebnisse beeinflussen keinen Ersatz; kein automatischer Neuversuch. 16 neue plus193 bisherige Fälle bestanden,763 inventarisiert; Windows-Normalbuild erfolgreich ohne Start. Zwei Moduldeklarationen plus zwei neue Dateien,838 frühere Eingaben und bisherige Körper erhalten. Zwei Berichtshilfenfehler dokumentiert/korrigiert; Quell-/Buildstand unverändert. Mac-SDK/Hardware und Slint-Mainloop-Anbindung/normale UI offen. Fragen #261/#264 offen, Gesamtauftrag Todo. Bericht: work/task155-macos-screen-controller-verification.json.


## TASK-0155 – privater Mac-Slint-Dienst (Fortsetzung 228)

[Slint-Dienst über vorhandenem Controller](macos-screen-pump.md) implementiert: schwacher normaler Timer, 50-ms-Aktiv-/250-ms-Abschlussdienst, kein Leerlauftimer; letzter Frontend-Drop reicht Besitzer an eine einzelne starke Abschlusskette ohne Referenzzyklus weiter. Unwiderrufliches Controller-Schließsignal verhindert Ersatz bei reentrantem Shutdown. Observer speichert nur Rust-Daten; tatsächlicher Slint-Kontextabbau meldet keinen erfundenen Endzustand. 13 neue echte Timerfälle ohne Fenster plus209 bisherige bestanden,776 inventarisiert; Windows-Normalbuild erfolgreich ohne Start. 844 Eingaben eingefroren,839 frühere exakt; bisherige Testkörper/Native-SDK-/Source-/Session-/Codec-Logik erhalten. Native Mac-Abnahme, privater UI-Adapter und normale UI offen. Fragen #261/#264 offen, Gesamtauftrag Todo. Bericht: work/task155-macos-screen-pump-verification.json.


## TASK-0155 – privater Mac-Slint-Adapter (Fortsetzung 229)

[Privater Befehl-/Statusadapter](macos-screen-ui.md) implementiert: ausdrückliches Profil, getrennte Picker-/Capture-/Live-/Abschlusszustände und Fehler, schwache Callback-Besitzer, reentrante Pump-Benachrichtigung ohne verlorenen Wake. Abschluss verlangt vorhandene Raum-/Join-/Selection-Barrieren und obligatorischen externen Besitzernachweis; kein automatischer Quit. Normale UI, Vorschau und Originalbereitschaft gesperrt. 16 neue plus222 bisherige Rustfälle bestanden,792 inventarisiert; Windows-Normalbuild erfolgreich ohne Start. 847 Eingaben eingefroren,839 frühere exakt. Ein Wrapper-Vorprüfungsfehler vorCargo und zwei Lesefehler erhalten; CargoA1 vollständig erfolgreich. Reale Mac-Abnahme und produktiver externer Abschlussnachweis fehlen; Fragen #261/#264 offen, Gesamtauftrag Todo. Bericht: work/task155-macos-screen-ui-verification.json.


## TASK-0155 – Mac-Auswahl-/Filterfreigabe (Fortsetzung 230)

[Konkreter Auswahl-/Filterbeleg](macos-screen-quiescence.md) ergänzt: vorhandene Registry/Selection-Lease plus vor Retain zugelassene Main-Lieferung, unwiderrufliche Schließsperre und typisierte Beobachtung bis zum privaten UI-Adapter. Verworfene Lieferung, Unwinding oder Poisonierung bestätigen kein Ende. Raum-/Join-/Selection-Barrieren und Nachweis anderer Besitzer bleiben erforderlich; keine normale UI oder neuer Quit. 18 neue plus238 bisherige Rustfälle bestanden,810 inventarisiert. Drei Cargo-Befehle und ganzer Wrapper erfolgreich; Windows-Normalbuild bytegleich ohne Start. 850 Eingaben eingefroren,839 frühere exakt. Ein Abschlusshelfer-Syntaxfehler mit altem Stand erhalten/repariert, keine Rust-/Laufzeitfehler. Reale Mac-Abnahme und Joiner-Nachweis abgebrochener Vorbereitung bleiben offen; Fragen #261/#264, Gesamtauftrag Todo. Bericht: work/task155-macos-screen-quiescence-verification.json.


## TASK-0155 – Mac-Worker-Joins (Fortsetzung 231)

[Tatsächliche Joins im privaten Rückbau](macos-screen-joins.md) ergänzt: gleiche Registry reserviert vor OS-Spawn, eindeutiger Handle bleibt in bestehenden Source-/Encoder-Joinern, Freigabe erst nach tatsächlichem Join einschließlich TLS. Fertig, Drop oder verlorener Job genügt nicht. Native Konstruktoren beobachtet, alte Wrapper nur Test-Fixtures. UI verlangt Worker-, Picker-, Raum- und andere Besitzerbelege. 21 neue plus256 bisherige Rustfälle bestanden,831 inventarisiert; beide tatsächlichen Joiner einschließlich blockiertem Destruktor/Rückbau geprüft. Drei Cargo-Befehle und ganzer Wrapper erfolgreich, Windows-Normalbuild bytegleich ohne Start. 854 Eingaben eingefroren,841 frühere exakt. Ein Abschlussvergleich zu rustfmt-Closure-Klammern repariert, alte Belege erhalten. Normale UI, Originalaufnahmeadapter und reale Mac-Abnahme offen; Fragen #261/#264, Gesamtauftrag Todo. Bericht: work/task155-macos-screen-joins-verification.json.


## TASK-0155 – Geordnete Mac-Originalbilder (Fortsetzung 232)

[Privater Originaleingang](macos-screen-recording.md) implementiert: ausdrückliches Profil und eigene Freigaberevision vor Capture-Start, bestehende drei BGRA-Puffer als exklusive FIFO, kein stilles Ersetzen. Überlast/übersprungener Callback terminal; angenommener Präfix bleibt bei Stop/Fehler/Pool-Abschluss auslesbar. Konverter und genaue rohe Zeit-/Farbbelege wiederverwendet, eigene geliehene OriginalFrame-Grenze. Noch keine gespeicherte Originalspur: Anbindung an vorhandene Aufnahme-/Codec-/Archive-Kette und qualifizierte SCK-Idle-Politik folgen. 293 ausgewählte Rustfälle bestanden (16 neu),847 inventarisiert; A1-Testkompilierfehler erhalten und Testvergleich korrigiert; A2-Fehler eines früheren Live-Testhelfers samt tatsächlichem Binary erhalten, begrenztes Warten auf synthetische Bildannahme ergänzt; A3 drei Cargo-Befehle und ganzer Wrapper erfolgreich. Tatsächliche Binaries lokal gesichert,Windows-Normalclient nicht gestartet. 856 Eingaben je Versuch eingefroren,849 frühere exakt. Reale Apple-Abnahme und Fragen #261/#264 offen;normale UI gesperrt,Gesamtauftrag Todo. Bericht: work/task155-macos-screen-recording-verification.json.


## TASK-0155 – Mac-Originalstatus (Fortsetzung 233)

[Statuskorrektur im privaten Originaleingang](macos-screen-status.md): Idle und anfängliche Startmeldung erzeugen weder Bilder noch Verlust. Blank/Suspend/unerwarteter Stop oder Start nach Complete unterbrechen die Zulassung und erhalten das angenommene Präfix. Gleiche Flight-/Shared-/Pool-/Retirement-Kette; Live-Zähler erhalten. Zwölf neue plus293 frühere Rustfälle bestanden,859 inventarisiert; tatsächliche Mutex-Konkurrenz und vorhandene Besitzer geprüft. Drei Cargo-Befehle und ganzer Wrapper erfolgreich, tatsächliche Binaries lokal gesichert, normaler Windows-Client nicht gestartet. 858 Eingaben vor Cargo eingefroren,851 frühere exakt. Vorhandene ABI-Prüfung und primäre SDK-/Bindungsquellen abgeglichen; echte Mac-Abnahme und Aufnahme-/Archive-Anbindung offen. Normale UI gesperrt; Fragen #261/#264, Gesamtauftrag Todo. Bericht: work/task155-macos-screen-status-verification.json.


## TASK-0155 Fortsetzung 234: privater Mac-Screen-Originalwriter

Das [Writer-Backend](macos-screen-writer.md) bindet qualifizierte Originalbilder an Take, Raum-Zeitursprung, Profil und Originalfreigabe und führt sie durch den vorhandenen strengen Screen-Codec sowie die tatsächlichen Video-/Speicher-/Archivbesitzer. 342 ausgewählte Rustfälle bestanden (14 neue, ein bisheriger manueller AVC-Replayfall ignoriert); Windows-Normalbuild und Android-ARM64-cdylib gebaut, nicht gestartet. Der native Source-/MainThread-Adapter, gemessene Intervallbildung und echte Mac-Abnahme folgen. Normale Mac-UI bleibt gesperrt; Gesamtauftrag weiter Todo.


## TASK-0155 Fortsetzung 235: privater Mac-Screen-Originalmodus

Der [Originalmodus](macos-screen-original-source.md) verbindet den bestehenden MainThread-Quellbesitzer mit dem Writer: Bildintervalle aus Folgeframe/authentischem Stop und Produzentenabschluss erst nach tatsächlichem SDK-Ende und Quell-Join. 363 Rustfälle bestanden (21 neue), ein bestehender manueller Replayfall ignoriert; Windows gebaut, nicht gestartet. Reale Mac-Abnahme, Raum-/Mehrspur-Anbindung und Live-Beobachtung fehlen; Intervalle über eine Sekunde bleiben derzeit Teilbestand. Normale UI gesperrt, Gesamtauftrag Todo.


## TASK-0155 Fortsetzung 236: statische Mac-Originalpräsentation

[Begrenzte gehaltene Bilder](macos-screen-static.md) lösen die frühere Ein-Sekunden-Grenze für statischen Inhalt mit demselben qualifizierten Bildbeleg, expliziter SEI-v2-Provenienz und unveränderten Verlust-/Rückbau-/Join-Grenzen.373 Rustfälle bestanden (10neue), ein bestehender Replayfall ignoriert; Windows gebaut und nicht gestartet. Raum-/Mehrspur-/Live-Anbindung und echte Mac-Abnahme bleiben offen; normale UI gesperrt, Gesamtauftrag Todo.


## TASK-0155 Fortsetzung 237: gemeinsamer Mac-Screen-Observer

Der [unabhängige Live-Abgriff](macos-screen-observer.md) verwendet die geordnete Originalquelle und ihre qualifizierten Bilder. Live-Fehler, Drop und Freigabewiderruf ändern die Originalaufnahme nicht; Callback-Abschluss ersetzt keinen Encoder-/OS-Join. 390 Rustfälle bestanden (17 neue), ein bestehender Replayfall ignoriert; Windows gebaut und nicht gestartet. Raum-/Mehrspur-/Main-Anbindung und echte Mac-Abnahme fehlen weiterhin; normale UI gesperrt, Gesamtauftrag Todo.


## TASK-0155 Fortsetzung238: privater Mac-Screen-Raumpfad

Der [Original-/Raumbesitzer](macos-screen-room.md) verwendet denselben Main-Picker und begrenzten Rust-Kanal zum bestehenden Mehrspur-Recorder. Quellenjoin, Originalwriter-/Archivabschluss und tatsächlicher Livejoin bleiben getrennt; Livefehler ändern Original-Saved nicht.435 Rustfälle bestanden,13 neu;drei bestehende manuelle Windowsfälle ignoriert. Windows und Android ARM64 gebaut,nicht gestartet. Private Ein-Take-Fähigkeit; normale Mac-Factory/Quellenwahl/UI, Übergänge zwischen Takes und echte Mac-Abnahme weiter offen. Gesamtauftrag Todo.


## Private Mac screen factory and room lease — continuation239

See [macos-screen-factory.md](macos-screen-factory.md). Explicit room-origin selection and a fresh Main channel per take now use the existing factory/choices watch. Genuine Core Scope/Recorder/identity-lease tests cover prepare/start/stop,interrupt,replacement and disconnect,including actual source/live/Main retirement barriers. 450 selected cases passed,7 new,8 existing manual cases ignored;Windows and ARM64 Cargo builds retained locally and not launched. Normal Mac UI remains gated;full signaling and actual Mac acceptance remain open. Detailed source/attempt/history/hash proof is recorded locally;no attachments.


## Private Mac screen live/original handoff — continuation240

See [macos-screen-handoff.md](macos-screen-handoff.md). Explicit same-room live-to-original and ended-original-to-live requests wait actual SDK/source/live/selection joins. A bound Rust Main lease also holds real Core identity through live-only shutdown and rejects late admission. Eleven new room/lease cases;461 selected passed,8 existing manual cases ignored. Windows normal binary verified and not launched;prior ARM64 retained without rebuild because all changes Mac/test gated. Normal Mac UI and real platform acceptance remain pending. Full failed/current source and artifact proof retained locally;no attachments.


## Private Mac screen through the real coordinator — continuation241

See [macos-screen-signaling.md](macos-screen-signaling.md). Eight new cases connect the productive Core recording factory/Io/clock/archive choice and Main room lease through actual isolated coordinator HTTP/WS,including duplicate prepare/stop,two originals with live handoff,SDK/codec barriers,disconnect,restart and fresh retry. 469 selected passed,8 existing manual cases ignored. SDK/16x16 pixels/profile/AVC remain synthetic;no real Mac or mixed-peer acceptance. Only existing workspace dev dependencies were linked;product/runtime sources unchanged. Windows client built and not launched,prior ARM64 retained. Full failed/current source/artifact/helper-incident evidence local;no attachments.

## Mac screen with a second actual native Core participant

TASK-0155 continuation242: six additional coordinator/Core/RTC Screen cases,475 selected Rust cases pass;encoded SPS/PPS/IDR reception,separate consent,source/peer joins,unready-peer rejection and original/identity preservation. New64x64 synthetic SDK/codec fixture;no decoder or Mac/Web acceptance. All prior test bodies/product/runtime/lock exact;881 frozen inputs,5 test-helper files changed,2 new. Failed A1/evidence retained. Normal Windows build retained/not launched,prior ARM64 retained/no rebuild. Overall Todo;questions261/264 open. See [macos-screen-peer.md](macos-screen-peer.md).


## macOS Screen completion publication

See [macOS Screen join publication and capture scheduling](macos-screen-parallel.md) for the reproduced asynchronous completion/publication race, its deterministic regression, strict loss-preserving positive-fixture coordination, bounded codec-fault window and final two-thread validation. Real Apple and Web/native acceptance remain pending.


### Privater Mac-Screen und echter Web-Decoder (TASK-0155, Fortsetzung 244)

[Interop-Nachweis](macos-screen-interop.md): tatsächliche H.264-Dekodierung in beiden SDP-Rollen, getrennte Freigaben, Saved-Originale, Quellenwechsel und RTC-Neuaufbau; SDK/Picker synthetisch, Windows-Testcodec. Gesamtauftrag Todo. Lokaler Report: work/task155-macos-screen-interop-verification.json.


### Beidseitiger Web-/Native-Nachweis und Saved-MP4 (TASK-0155, Fortsetzung 245)

[Duplex-Nachweis](macos-screen-duplex.md): produktive Kamera-/Screen-/Opus-Empfänger, unabhängige Pause, Hochformat und RTC-Neuaufbau in beiden SDP-Rollen; alle Saved-Screen-MP4s dekodiert. Windows-Testcodecs, synthetischer Mac-SDK. Gesamtauftrag Todo. Report: work/task155-macos-screen-duplex-verification.json.


### Vollständiger Host-Disconnect/Resume gegen Web (TASK-0155, Fortsetzung 246)

[Host-Resume-Nachweis](macos-screen-resume.md): tatsächliche Decoder-/Audiobesitzer halten die Identität bis zu ihren Joins; derselbe Store und Saved-Bestand werden mit frischen Empfangsports in beiden SDP-Rollen wieder aufgenommen. Capture bleibt bis zur ausdrücklichen Freigabe aus; Saved-MP4s erneut dekodiert. Windows-Testcodecs, synthetischer Mac-SDK; Gesamtauftrag Todo. Report: work/task155-macos-screen-resume-verification.json.


### Späte native Medienfreigabe (TASK-0155, Fortsetzung 247)

[Core-Medienfreigabe](native-media-capability.md): neu freigegebene Sendefähigkeiten erneuern betroffene RTC-Links über vorhandene Joins und Generationen. Pause/Wechsel erneuern keine angebotenen Slots. Automatisch dekodiertes Screen-Live nach Host-Resume in beiden SDP-Rollen, Saved-Bytes und Identität erhalten. Windows/ARM64 gebaut; Apple-/Gerätenachweise offen. Gesamtauftrag Todo. Report: work/task155-native-media-capability-verification.json.


### Späte Kamera-/Audiofreigabe (TASK-0155, Fortsetzung 248)

[Späte native Medien](native-media-late.md): private raumlokale Core-Adapter, tatsächliche H.264-/Opus-Dekodierung in beiden SDP-Rollen, keine manuelle RTC-Hilfe. Gleiche Raumidentität und Lease; Pause/Resume ohne weiteren Linkwechsel, Screen läuft weiter. Normale UI-Freigaberegel und frühere Nachweise erhalten. Kein Apple-/Gerätenachweis. Gesamtauftrag Todo. Report: work/task155-native-media-late-verification.json.


### Medienfreigabe während Originaltransfer (TASK-0155, Fortsetzung 249)

[Medienfreigabe und Transfer](native-media-transfer.md): automatischer RTC-Wechsel am belegten segmentweisen Teilfortschritt, tatsächliche H.264-/Opus-Dekodierung, Original-/Identitätsbytes und Lease erhalten. Native-/Web-Host, Kontrolllauf, fortgesetzter ACK und wiederholte Exporte. Keine späte UI-Freigabe oder Apple-/Geräteabnahme. Gesamtauftrag Todo. Report: work/task155-native-media-transfer-verification.json.


### iOS-Scene und privates Profil (TASK-0155, Fortsetzung 251)

[iOS-Lifecycle und Profil](ios-lifecycle.md): UIKit-Scene-Rückrufe und Foundation-Application-Support im Quelltext an vorhandene Lifecycle-/Store-Logik gebunden; zunächst suspendiert, kein automatischer Raum-/Quellen-/Take-Neustart. 17 ausgewählte Rustfälle bestanden, darunter echte Raum-/Identitätslease bis zum tatsächlichen Medienchild-Join und ausdrücklicher Resume mit identischen Saved-Bytes. Windows-Unit/EXE und Android-ARM64-Bibliothek tatsächlich neu gebaut, normale Apps nicht gestartet; Android-ELF mit16-KiB-LOAD-Ausrichtung. Alle973 alten Unitnamen erhalten,983 inventarisiert; keine volle Suite. iOS-Rust/SDK/ABI/Laufzeit noch ungeprüft. Neuer echter Apple-SDK-Headercheck vorbereitet. Keine Paketversion geändert; nur direkte Native-Kante auf bereits gesperrtes objc2-ui-kit0.3.2. Nächste unabhängige Arbeit: ausdrückliche private Original-/Exportablage. Gesamtauftrag Todo; Fragen261/264 offen, keine neue Kontaktaufnahme oder Anhänge. Lokaler Bericht: work/task155-ios-lifecycle-verification.json.


### Interne iOS-Original-/Exportablage (TASK-0155, Fortsetzung 252)

[iOS-Ablage](ios-storage.md): ausdrückliche Slint-Auswahl unter Foundation Documents, Profil weiter in Application Support. Logische V2-Archivwahl ohne Containerpräfix nur für das konfigurierte App-Profil; unveränderte V1-Standardprofile und alte absolute Auswahlen bleiben erhalten. Kein Ersatz fehlender Ablage. 30 ausgewählte Rustfälle bestanden, alle358 Core-/983 Native-Altnamen erhalten,364/985 inventarisiert. Tatsächliche Windows-Slint-Callbacks, echter Core-Dateiexport mit4800 exakten F32-Samples, Wiederholung und Originalerhalt, tatsächliche Joins und freigegebene Archiv-/Profil-Leases. Core/Unit/Windows-/UI-Build und Android-ARM64-Bibliothek gebaut; normale Apps nicht gestartet, ARM64-ELF mit16-KiB-LOAD-Ausrichtung. A1:5 neue Fälle bestanden,1 Test-Inventarlesung scheiterte an der eigenen Windows-Lockdatei; Stand/Log/Core-EXE erhalten. A2 trennt Dateninventar von tatsächlichen OS-Leaseprüfungen, Produktquellen gegenüber A1 exakt. Keine neue Abhängigkeit oder Lockänderung. Apple-SDK/Laufzeit, externe Dokumentfreigabe und reale Geräteabnahme offen. Gesamtauftrag Todo; Fragen261/264 unverändert. Report: work/task155-ios-archive-verification.json. Keine Anhänge.


### iOS-Dateikopie (TASK-0155, Fortsetzung 253)

[iOS-Dokumentkopie](ios-documents.md): ausdrückliche Einzeldateiauswahl aus dem aktuellen fertigen App-Export, UIKit-asCopy-Adapter im Quelltext, keine Nutzung oder Persistenz externer Ergebnis-URLs. Quelle und Vorgang bleiben bis Ergebnis/Abbruch plus Picker-Dismissal gehalten; neue Core-Raum-/Dateiaufträge sind gesperrt. 23 ausgewählte Rustfälle bestanden, vier neu; alle985 bisherigen Native-Testnamen erhalten,989 inventarisiert. Gemeinsamer Core und ganze Lockdatei unverändert,364 Core-Namen aus dem letzten Nachweis übernommen. Tatsächlicher Windows-Slint-/Core-Dateiexport mit4800 exakten F32-Samples und erhaltenen Originalen; synthetische Dateikopie bytegleich, alte Rückrufe, Cancel, Lifecycle-Generation und Close geprüft. Windows normal/unit/UI und Android-ARM64 gebaut, normale Apps nicht gestartet; ARM64-LOAD-Ausrichtung16KiB. A2:3 neue Fälle bestanden,1 neuer Test erwartete Unix-Pfadtrenner auf Windows; Stand, Log und Unit-EXE erhalten. A3 korrigiert nur den Path-Vergleich im neuen Test, Produktcode exakt. Der neue Prüfclient hatte danach einen Result-Importkonflikt; A4 qualifiziert ausschließlich dessen Stand-in-Typ. Bestandene A3-Unit-/Normalbelege werden ohne Wiederholung verwendet. Apple-SDK-/Rust-/ABI-/Linkprüfung sowie reale Files-/Provider-/Medienabnahme bleiben offen. Kein kompletter ZIP-/Verzeichnisgrant-/Ziel-Prüfsummennachweis. Gesamtauftrag Todo, Fragen261/264 offen. Report: work/task155-ios-documents-verification.json. Keine Anhänge.


### iOS-Mikrofonfreigabe und passive Audiorouten (TASK-0155, Fortsetzung 254)

[iOS-Audio](ios-audio.md): ausdrückliche AVAudioApplication-Frage und einmaliges, begrenztes Routeninventar als Quelladapter. Native Status-/Portobjekte bleiben am Hauptthread; kein Zugriff beim Start, keine Kategorie-/Modus-/Aktivierung, keine implizite Quellenwahl oder Aufnahme. Der Prozessplatz für eine offene Systemfrage bleibt über das Schließen der UI bis zum tatsächlichen Rückruf belegt. Alte oder doppelte Antworten können keine neue Frage freigeben; der Callback-Boolean autorisiert keine Quelle, die Anzeige liest den aktuellen Status neu. 33 ausgewählte Rustfälle bestanden, 13 neu; alle 989 bisherigen Native-Testnamen erhalten, 1002 inventarisiert. Alle 132 Core-Eingaben und die ganze Lockdatei bytegleich, bisheriges 364-Namen-Core-Inventar übernommen; kein neuer Core-Testlauf. Tatsächlicher Windows-Slint-Durchlauf mit synthetischem Backend bestätigt zehn Zulassungsbarrieren, echte Callback-Threads, Denied/Granted-Neuabfrage, bekannte Nichtzustellung, doppelte/späte Rückrufe über Besitzerwechsel und tatsächlichen DeviceUi-Shutdown/Join. Kein Systemdialog, Capture oder Netzwerk. Windows-Unit, Normalclient und Prüfclient sowie Android-ARM64-Library offline/locked gebaut; normale Apps nicht gestartet, ARM64-LOAD-Ausrichtung 16KiB. Sechs Cargo-Aufrufe erfolgreich, keine Compiler- oder Testfehler. Betroffene Format- und unabhängige XML-/Plist-Prüfung bestanden. Foundation-Bundle-Feature ergänzt, keine neue Cargo-Abhängigkeit oder Paketversion. Kleines veröffentlichtes Binding-Quellarchiv nur als Referenz gelesen. iOS-Rust-/SDK-/ABI-/Linkprüfung, reale Freigaben/Routen und Medienadapter bleiben offen. Gesamtauftrag Todo, Fragen #261/#264 unverändert. Report: work/task155-ios-audio-verification.json. Keine Anhänge.


### iOS-Audio-Session und tatsächlicher Quellen-Join (TASK-0155, Fortsetzung 255)

[iOS-Eingangsbesitzer](ios-input.md): privater AVAudioSession-Quelladapter mit ausdrücklicher Port-UID, Aktivierung vor bevorzugtem Eingang, tatsächlichem Routen-/Hardwareformat und vier begrenzten Observern am Hauptthread. Normaler iOS-Quellenfactory-Pfad und passive UI bleiben unverändert gesperrt; AudioQueue-/PCM-Provider und normale Quellenanbindung fehlen noch. Die vorhandene Source meldet einen iOS-Joinbeleg erst nach tatsächlichem Thread-Join in close/Drop. Ended-Meldung, Stop und abgebrochener Close geben die Session nicht frei. Unbestätigte Providerfreigabe oder Panik sperrt den Prozessplatz; keine Deaktivierung während gehaltenem Thread. 49 ausgewählte Rustfälle bestanden, 17 neu; alle 1002 bisherigen Native-Testnamen erhalten, 1019 inventarisiert. Echte synthetische Quellthreads nach Ended gehalten, async Cancel und synchroner Drop, Aufnahme-Startgrenze, Generation/Ereignisrennen, Routen-/Formatabweichung und partielle Rücknahme geprüft. Ganze Cargo.lock und alle 132 Core-Eingaben exakt; 364 Core-Namen übernommen, kein neuer Core-Testlauf. Windows-Unit/Normalclient und Android-ARM64 offline/locked gebaut, normale Apps nicht gestartet; LOAD-Ausrichtung 16KiB. Fünf Cargo-Aufrufe erfolgreich; betroffene Formatprüfungen bestanden. Kein erneuter UI-, Geräte-, Apple-, Mikrofon-/PCM- oder Thermiklauf. iOS-Systemaufrufe wurden hier nicht ausgeführt. Bestehende Dokumentpräfixe und frühere Belege erhalten; keine neue Abhängigkeit/Paketversion, kein neuer Download. Apple-SDK-/Rust-/ABI-/Link und reale Routen-/Freigabe-/Close-Abnahme offen. Gesamtauftrag Todo; Fragen #261/#264 unverändert. Report: work/task155-ios-input-verification.json. Keine Anhänge.


### Privater iOS-AudioQueue-Eingang (TASK-0155, Fortsetzung 256)

[iOS-Eingang](ios-input.md): konkrete iOS-AudioToolbox-Quellimplementierung mit AVAudioSession-Zugriff und exakt bestätigtem F32-Format, drei nativen Puffern, vorhandenem Acht-Block-Pool und gemeinsamer Live-/Original-Timeline. Keine Queue-UID-Wahl. Callback-Sperren, partielle Konstruktion, synchrones Stop/Dispose und Callback-Drain; ungewisse Freigabe hält Queue-Platz und Session. 81 ausgewählte Rustfälle bestanden, sieben neu; alle 1019 alten Native-Namen erhalten, 1026 inventarisiert. Echte synthetische Callback-/Source-/Writer-Threads, 4.800 Stereo-Sampleframes beziehungsweise 9.600 Float32-Werte und exakte 38.456-Byte-WAV geprüft. Alle 132 Core-Eingaben, bisherige gemeinsame Queue-/PCM-Logik, Source-/Join-Logik und ganze Cargo.lock unverändert. Zwei bereits aufgelöste Zielabhängigkeiten für iOS ergänzt, keine neue Paketversion oder Installation. Windows-Unit/Normalclient und Android-ARM64 offline/locked gebaut; normale Apps nicht gestartet, kein UI- oder Gerätelauf. Ein anfänglicher neuer Testassertions-Compilefehler ist gesichert und korrigiert; fünf abschließende Cargo-Aufrufe erfolgreich. Apple-SDK-/Rust-/ABI-/Link und reale Queue-/Session-Abnahme fehlen. Normale iOS-Factory bleibt unverfügbar, bis aktive Portbestätigung, main-thread Besitzer und frischer Zugriff beim Live-/Originalwechsel angebunden sind. Gesamtauftrag Todo; Fragen #261/#264 offen. Report: work/task155-ios-queue-verification.json. Keine Anhänge.


### Verfügbare iOS-Eingänge ausdrücklich prüfen (TASK-0155, Fortsetzung 257)

[iOS-Eingang](ios-input.md): eigene Slint-Aktion für kurz aktivierte Eingangsprüfung, aktuelle Freigabe und aktive Idle-Scene vorausgesetzt. Gemeinsamer Session-Prozessplatz, Vorbereitung und Rücknahme; höchstens128 echte Ports/4096 UTF16-Einheiten, keine doppelte UID, Default-/Formatbehauptung oder Portpräferenz. Ergebnis erst nach bestätigter Deaktivierung/Idlerücknahme, ungewisser Abschluss sperrt den Platz. Keine Queue, Aufnahme oder Access-Freigabe, kein automatischer Abruf. Passive Routen-/Freigabeaktionen bleiben unverändert. 49 aktuelle effektive Rustfälle bestanden, acht neu;87 bestandene Ausführungen einschließlich38 gezielter Wiederholungen nach letzter Generationskorrektur. Alle1026 bisherigen Native-Namen erhalten,1034 inventarisiert;132 Core-Eingaben und ganze Cargo.lock exakt. Tatsächlicher Windows-Slint-Prüfclient mit synthetischem Backend:11 Barrieren, sieben aktive/eine passive Abfrage, leere/fehlgeschlagene Listen, verlorene Freigabe, kurzer Suspend/Resume, Reentry und Shutdown;0 Quellen, DeviceUi gejoint. Windows-Unit/Normal/UI und Android-ARM64 offline/locked gebaut, LOAD-Ausrichtung16KiB; alle sieben Cargo-Aufrufe erfolgreich. A2-UI/Normal und unveränderte Source-/Queue-Tests nach nur iOS-/Test-Modulkorrektur übernommen; kein unnötiger erneuter UI-Lauf. Kein Apple-/Systemdialog-/Geräte-/Aufnahmenachweis. Normale iOS-Factory bleibt bis Portfreigabe und tatsächlichem Session-/Source-Besitzer unverfügbar. Fragen #261/#264 und Gesamtauftrag offen; Todo. Report: work/task155-ios-probe-verification.json. Keine Anhänge.


### Besitzer für aufeinanderfolgende iOS-Quellen (TASK-0155, Fortsetzung 258)

[iOS-Eingang](ios-input.md): privater main-thread Besitzer für feste ausdrückliche UID/Lifecycle-Generation und aufeinanderfolgende echte Live-/Original-Sources. Frischer Session-Besitzer/Access pro Quelle; nächste Vorbereitung erst nach tatsächlichem Source-Join und vorhandener Rücknahme. Busy-Anfrage und Ended-Meldung entziehen der laufenden Quelle nicht den Zugriff. Close behält die Session während Pending; unsichere Freigabe/Thread oder Rücknahme sperren ohne Wiederholung. Kurzer Suspend/Resume macht die alte Wahl ungültig, auch bei später angelegter Session. Zehn neue portable Fälle mit echten Source-Threads;59 gezielte Rustfälle bestanden, alle1034 bisherigen Native-Namen erhalten/1044 gelistet. 132 Core-Eingaben, ganze Cargo.lock und bestehende Session-/Queue-/Source-Laufzeitkörper unverändert. Windows-Unit/Normal und Android-ARM64 tatsächlich offline/locked gebaut,16KiB-LOAD-Ausrichtung. Kein neuer UI-/Apple-/Geräte-/Sensorlauf. Normale iOS-Factory bis exakter Quellenfreigabe, begrenzter Hauptthread-Anforderung und Eventloop-/Worker-Schließgrenze weiter gesperrt. Fragen #261/#264 und Gesamtauftrag offen; Todo. Report: work/task155-ios-owner-verification.json. Keine Anhänge.


### Gemeinsame iOS-Schließgrenze (TASK-0155, Fortsetzung 259)

[iOS-Eingang](ios-input.md): normaler iOS-Client verwendet SessionClose mit tatsächlichem Session-Join und Auswahlrücknahme; Dokumentpicker meldet bestätigten Abschluss an denselben Hauptthread-Besitzer. Erst beide Grenzen erlauben das Eventloop-Ende. application-closing sperrt Oberfläche, direkte Commands und verspätete Snapshots. 25-ms-Timer nur beim Schließen, kein neuer Worker/Leerlaufpoller. Unerwarteter Loop-Return erhält einen main-thread CFRunLoop-Defaultmodus-Pump; Rückgabecode ist kein Join. Native iOS-/CF-/UIKit-/SDK-/ABI-/Link-/Geräteprüfung offen; Headerfixture ergänzt. 57 bisherige Rustfälle bestanden, alle1044 Native-Namen erhalten. Acht finale Windows-Slint-Schließszenarien mit echten gehaltenen Session-Threads und synthetischem Picker; insgesamt15 Ausführungen nach Reentry-Verstärkung. Tatsächlicher Core-/Dateiexport-UI-Regressionslauf mit unverändertem Export/Originalbestand bestanden. Finaler Normal-/Close-UI-Build ausA2, unveränderteA1-Unit-/Standalone-Storagepfade mit korrekter Herkunft übernommen. Windows und Android ARM64 offline/locked gebaut, alle9 Cargo-Aufrufe erfolgreich;16KiB-LOAD-Ausrichtung. Core132/Audio31/Cargo.lock und bestehender SessionClose-/UIKit-Provider exakt. Mikrofonfactory bis genauer Quellenfreigabe, begrenzter main-Anforderung und Besitzerintegration weiter gesperrt. Fragen #261/#264 und Gesamtauftrag offen; Todo. Report: work/task155-ios-close-verification.json. Keine Anhänge.


### Begrenzte iOS-Worker/main-Brücke und PRIDE (TASK-0155, Fortsetzung260)

[iOS-Eingang](ios-input.md): private bounded Factory-Brücke mit einem Anfrage-/Antwortplatz,2s Deadline, Lifecycle-/Abbruch-/Besitzerprüfung; nur Rust-Access in Antwort, tatsächliche Source auf bestehendem Arbeiter. Main hält native Session bis echtem Source-Join und bestätigter Rücknahme; Joinbenachrichtigung darf bei Panik nicht joined-CV-Publikation verhindern. Permanenter Dispatcherfehler wird nicht erneut versucht, Sessionfehler bleiben typisiert. 73 gezielte Rustfälle bestanden,14 neue, nach Verstärkung14 Wiederholungen:87 Ausführungen;1058 Namen/all1044 frühere erhalten. Windowsnormal und AndroidARM64 offline/locked gebaut,6 Cargo-Aufrufe alle0,16KiB-LOAD geprüft. A2 betrifft nur iOS/Test-Brücke; unveränderteA1-Plattform-/59 alten Testpfade korrekt übernommen. A3 nur Dokumentation für Nutzer339. Kein neuer UI/Core-Gesamtlauf.33 alte Session-Testkörper/132Core/Main/UI/Close/UIKit/Queue/Cargo.lock exakt. Normale iOS-Factory bis genauer Quellen-/Raum-/Schließbesitzerintegration gesperrt. PRIDE-Unteraufträge174/175 ausdrücklich beauftragt; fehlende Codex-Begleitdatei versionsgleich repariert, Toolzugriff bestätigt.174 alleiniger Xcode-MacAppStore-/Rustbesitzer nach Nutzer339,175 folgt seriell. Erster Mac-Check tatsächlich versucht, bei fehlendem vollständigem Xcode beendet; SDK-Teilbefunde/Compiler-/Link-/Geräteabnahme über Kinder, noch nicht akzeptiert. Fragen264/338 beantwortet;261 offen. Gesamtauftrag Todo. Report: work/task155-ios-bridge-verification.json. Nur notwendiger1.31MB Quelltransfer plus7737B Delta bei174, kein Buildanhang.


### Mac-SDK-Korrekturen aus PRIDE übernommen (TASK-0155, Fortsetzung261)

[Mac-Kamera](macos-camera-source.md), [Videoencoder](macos-video-encoder.md): Vierdateien-Patch aus Kind174 nach echten SDK-Fehler-/Nachprüflogs und524 Quellen-SHAs bytegleich in ENVY integriert. Zwei Mac-unverfügbare Kamera-APIs entfernt; exaktes Format/Rate/Suspension/Uhr/Stop-/Join behalten. Nur Encoder-ABI-Fixture auf void*-Ausgabetyp korrigiert, Rustencoder exakt. Drei betroffene SDK-Syntax-/zwei Dylib-Linknachweise auf PRIDE verifiziert, zwei ARM64-Mach-O-Artefakte lesend gehasht; nicht geladen/ausgeführt. Voller Maccheck weiter bei fehlendem Xcode gescheitert, keine Mac-/iOS-Rust-/Slint-/Geräteabnahme.86 bestehende portable Kamera-/Encoderfälle auf vorherigem Windows-Unit erneut erfolgreich; wirksame kompilierte Eingaben unverändert, geänderte Rustdateien nur cfg(macos).15 Encoderfälle nur wegen fehlgeschlagener Helfer-Statuspersistenz wiederholt,101 beobachtete Passausführungen/86 bestätigte Exit0-Fälle; keine Testfehler. Kein neues Cargo/Windows/Android-Buildartifact nötig. Alle1058 Namen und132Core unverändert. Auswahl936 Eingaben/5 geändert/931 exakt, zwei weitere bestehende Plattformdokumente separat ergänzt; keine neue Produktdatei. Alle9 geänderten Bestandsdateien einschließlich beider Indizes manifestiert.174 bleibt Xcode-/Rust-/Macbesitzer nach339,175 folgt seriell; nur partieller Patch akzeptiert, Kinder bleiben offen. Alte Authfrage343 geschlossen,261 offen; keine Installationsfreigabe erneut fragen. Gesamtauftrag Todo, unabhängige iOS-Quellen-/Raum-/Schließbesitzerintegration fortsetzen. Report: work/task155-apple-review-verification.json. Keine Anhänge.


### iOS-Raumfreigabe und Schließabbruch (TASK-0155, Fortsetzung262)

[Privater iOS-Eingang](ios-input.md): UID aus Sources, einmalige Raumfreigabe
über den bestehenden Auswahlbesitzer, alte Factory-Kopien nach Consentende
gesperrt. SessionClose bricht wartende Anfragen vor Stop/Join ab; main hält
den nativen Besitzer bis zum tatsächlichen Source-/Queue-Ende und räumt danach
die Auswahl außerhalb nativer Aufrufe auf. Normale iOS-Auswahl/Factory weiter
gesperrt; gemeinsame Playback-Session und Apple-/Geräteabnahme fehlen.

96 gezielte Fälle bestehen, zehn neu; sieben bestehende Bildschirmtests
ignoriert, 1058 Testnamen erhalten und 1068 inventarisiert. Sechs Windows-Cargo-
Kommandos sowie Android ARM64/16KiB erfolgreich. Erster Unit-Compileversuch
mit sieben Diagnosen gesichert und korrigiert; keine Laufzeittestfehler.
A3 ändert gegenüber A2 ausschließlich den iOS-Controller; Windows-/Unit-Binaries
behalten ihre tatsächliche A2-Provenienz. Alle 132 Core-Eingaben und
499 übrige alte Rustdateien exakt; keine Paket-/Lockänderung oder Appausführung.

940 Eingaben: elf bisherige Dateien geändert, vier neu, 925 alte exakt;
zwei Indizes zusätzlich nur ergänzt. Ein notwendiger 31161-Byte-Quelldelta
liegt einmalig bei TASK-0174 und wird von TASK-0175 wiederverwendet. Kein
Buildartefakt angehängt. Apple-Werkzeuge laut Kindmeldung348 bereit, echte
Mac-/iOS-Rustprüfungen warten auf freie serielle Buildgrenze. Haupttask Todo;
UI-Freigabefluss und gemeinsame Audio-Session unabhängig weiterführen.
Report: work/task155-ios-scope-verification.json.


### Gemeinsame iOS-Audiositzung (TASK-0155, Fortsetzung263)

[Privater iOS-Eingang](ios-input.md) und [Audio](ios-audio.md): getrennte
Input-/Outputgenerationen binden den Sitzungsbesitzer an die tatsächlichen
Source- und Playback-Worker-Joins. Beide Reservierungen und bestätigtes
Queueende sind vor nativer Rücknahme erforderlich; unbestätigte Freigabe,
Panic und Poison bleiben gesperrt. Live/Original/Live kann den Eingang erst
nach dessen echtem Join bei weiter gehaltenem Output neu reservieren.

Separate native_duplex-Vorbereitung nutzt PlayAndRecord/Measurement/options0
mit exakter Input-UID und eingefrorener Output-UID/Format. Bisherige
Record-only-Standards bleiben erhalten. Normale iOS-UI/Factories weiter
gesperrt; nativer Ausgaberenderer und Worker/main-Ausgabeanfragen fehlen.
Portable Worker-/Zustandstests ersetzen keine Apple-/Geräteabnahme.

149 gezielte Fälle bestehen/0 ignoriert,15 neu;1068 alte Namen erhalten,
1083 inventarisiert. Windowsnormal und AndroidARM64/16KiB gebaut. Erster
Compileversuch mit genau einer Rust2024-Fixture-Lifetime-Diagnose gesichert;
nur die neue Testfixture erhielt präzises use<>. Danach fünf Windows-Cargo-
Kommandos und Android Exit0. Kein App-/Sensor-/Simulatorstart. Alle alten
Session-Assertions und SDK-Fixture-Checks sowie505 übrige alte Rustdateien
und132 Core-Eingaben erhalten; ganze Cargo.lock unverändert.

944 Eingaben: zehn bisherige Dateien geändert, vier neu,930 alte exakt;
beide Indizes zusätzlich nur ergänzt. Ein notwendiger32622-Byte-Quelldelta
liegt einmalig in TASK-0174 und wird von TASK-0175 wiederverwendet. Kein
Buildartefakt angehängt. Basis528, danach532 Apple-Buildinputs; tatsächliche
Übernahme/Apple-Prüfung steht aus. Gesamtauftrag bleibt Todo. Nächste Arbeit:
nativen Outputrenderer und begrenzte Ausgabeanfragen sowie den ausdrücklichen
iOS-Freigabe-/Auswahlfluss vervollständigen.
Report: work/task155-ios-duplex-verification.json.


### Privater iOS-Ausgabeadapter und Worker/main-Brücke (TASK-0155, Fortsetzung264)

[Audio](ios-audio.md) und [Eingang](ios-input.md): nativer iOS-Output über
die gemeinsame begrenzte Mac/iOS-AudioQueue-Engine, drei feste960-Frame-Puffer
und getrennter Rust-Ausgabeauftrag mit2s-Grenze. Native AVAudioSession bleibt
auf main, Queue-/Outputbesitzer auf dem bestehenden Playback-Worker. Stop,
Dispose und serieller Drain melden den nativen Beleg; tatsächlicher Workerjoin
bleibt separat nötig. Unbestätigtes Dispose hält Registrierung/Permit, Fehler
bleiben in der gemeinsamen Sitzung gesperrt.

Ausgabe zuerst und Live/Original/Live behalten dieselbe gewählte Session;
beantwortete Freigaben werden bis Claim/Abbruch nicht vorzeitig aufgeräumt.
Room.playback_factory bindet Ausgabe an einmalige Raum-/Auswahlfreigabe.
Die privaten choose_duplex/install_duplex/native_playback_factory sind ergänzt;
normale DeviceUi/main/Standardfactories bleiben unverändert. Sichtbarer
gemeinsamer Freigabefluss und die Factory-Anbindung fehlen noch.

162 gezielte Fälle bestehen/0 ignoriert,13 neu;1083 alte Namen erhalten und
1096 inventarisiert. Fünf Windows-Cargo-Kommandos und Android beim ersten
Versuch Exit0, Windowsnormal/Unit und AndroidARM64/16KiB gebaut. Kein Apple-
Build, App-/Sensor-/Simulatorstart oder Hardwarebeleg. Alte Bridge-/Queue-
Assertions und SDK-Checks sowie503 übrige alte Rustdateien/132 Core-Eingaben
erhalten; gemeinsame FFI und Mac-Nativadapter bytegleich. Cargo.lock unverändert.

948 Eingaben:16 bisherige geändert, vier neu,928 alte exakt; beide Indizes
zusätzlich nur ergänzt. Notwendiger38450-Byte-Quelldelta einmal in TASK-0174,
geteilte Referenz in TASK-0175; Basis532, danach536 Buildinputs. Kein
Buildartefakt angehängt. Übernahme und tatsächliche Apple-Prüfung offen; PRIDE
weiter nicht verbunden. Gesamtauftrag Todo, nächste Arbeit sichtbare Freigabe-/
Inventar-/Auswahlsteuerung und bindende gemeinsame Playbackfactory.
Report: work/task155-ios-output-verification.json.


### Raumgebundene iOS-Playbackfactory (TASK-0155, Fortsetzung265)

[Audio](ios-audio.md) und [Eingang](ios-input.md): main verwendet eine pro
Raumöffnung einmalig gebundene Ausgabe. Der zunächst stumme Playback-Port
reserviert die konkrete Auswahlidentität; der bestehende Recorder-freeze bindet
dasselbe Room-Backend. Alte Ports/Backendkopien lesen niemals eine spätere
globale Auswahl, auch dieselbe UID neu gewählt reicht nicht. Doppelte oder
geschlossene Ports, Quellenleerung, fehlender Input und unerwartete umgekehrte
Factoryreihenfolge bleiben gesperrt. Nur Rust unter Auswahlmutex; native
Session/Queue/Joins behalten ihre vorhandene Lebensdauer. Core unverändert.

178 unterschiedliche gezielte Fälle bestehen;186 erfolgreiche Ausführungen,
weil die acht neuen Fälle in beiden Substringfiltern Playback/Auswahl liefen.
Kein manuelles Wiederholen, keine Compiler-/Laufzeittestfehler. Sieben alte
Bildschirmtests ignoriert, keine neuen.1096 alte Namen erhalten/1104 inventarisiert.
Sechs Windows-Cargo-Kommandos und Android erster Versuch Exit0; Windowsnormal/
Unit sowie AndroidARM64/16KiB gebaut. Kein CoreActor-/App-/Sensor-/Simulator-
oder Applelauf. Künftig bei parallelem Auswahlfilter im Playbackkommando
--skip source_choices:: ergänzen.

950 Eingaben: sieben bisherige geändert, zwei neue,941 alte exakt; beide
Indizes zusätzlich nur ergänzt.515 übrige alte Rustdateien/132 Core-Eingaben,
alle bisherigen Auswahl-Assertions, native Adapter/Brücken/FFI/SDK-Fixture
erhalten. Notwendiger20524-Byte-Quelldelta einmal in TASK-0174, geteilte Referenz
in TASK-0175; Basis536, danach538 Buildinputs. Kein Buildartefakt angehängt.
Sichtbare iOS-Freigabe-/Inventar-/Auswahlsteuerung und Apple-/Gerätenachweise
bleiben offen, DeviceUi und Auswahlflags unverändert gesperrt. Gesamtauftrag
Todo, nächste Arbeit dieser konkrete UI-Freigabefluss.
Report: work/task155-ios-room-verification.json.


### Geprüfte iOS-Eingangswahl als Kandidatenfluss (TASK-0155, Fortsetzung266)

[Details und Grenzen](ios-input.md#fortsetzung266-geprüfte-eingangsliste-und-sicherer-auswahlfluss):
optionale Slint-Auswahlbindung mit genauem aktiv geprüftem UID-/Label-Inventar,
frischen Berechtigungs-/Lifecycleprüfungen, Ersetzen/Entfernen und sicherer
Rücknahme außerhalb des Auswahlmutex. Passive oder veraltete Listen erlauben
keine Wahl; Pending hält den bisherigen Besitzer und verhindert neue Quellen.
Berechtigungsverlust storniert Rust-Anfragen auch im gesperrten Raum, ohne
native Rücknahme vor tatsächlichen Workerjoins oder permanenten App-close.
Normales iOS-main bleibt im bisherigen Metadatenmodus, bis aktuelle Apple-
Rust-/SDK-/Linkbefunde geprüft sind. Die neue native Kandidatenbindung ist
vorbereitet; keine normal verfügbare iOS-Aufnahme/Wiedergabe behauptet.

A2:188 unterschiedliche gezielte Rustfälle erfolgreich, zehn neu; sieben alte
Bildschirmhardwarefälle ignoriert. Alle1104 alten Namen erhalten/1114 jetzt.
Beide echten Slint-Proben (neue Wahl und unveränderte Eingangsmetadaten) auf
Windows mit synthetischem Anbieter ausgeführt und DeviceUi tatsächlich
beendet/gejoint. Kein Capture, Apple-/Geräte-/CoreActor-/normaler App-Lauf.
A1 hatte einen vorhandenen Fixture-Race: sofortige Raumrücknahme konnte dem
noch nicht vorbereiteten Provider zuvorkommen. Der Testhelfer wartet jetzt
tatsächliches Prepared; alte Assertions, A1-Binary und Fehlerprotokoll erhalten.
Danach acht Windows-Cargo-Kommandos und Android erfolgreich; kein Compilerfehler.
Ein notwendiger Quelldelta an174, dieselbe Referenz für175; keine Buildanhänge.
953 eingefrorene Eingaben;942 alte exakt, acht vorherige geändert/drei neue;
beide Indizes zusätzlich nur ergänzt. Native Session-/Queue-/Brückenlogik, Core,
main, DeviceUi und Slint bytegleich. PRIDE bleibt unerreichbar, aktuelle
Apple-Übernahme/Kompilation unbestätigt; Frage261 unverändert offen.
Report: work/task155-ios-choice-verification.json.


### iOS-Auswahl mit tatsächlichen Raum-Workern (TASK-0155, Fortsetzung267)

[Integrationsmatrix und Grenzen](ios-input.md#fortsetzung267-auswahlcallbacks-und-tatsächliche-raum-worker-gemeinsam-prüfen):
Fünf neue Fälle verbinden echte Slint-Kandidaten-Callbacks und Rust-Raumfreigaben
mit Bridge, Sources, Playback und tatsächlichen Threadjoins. Geprüft sind
Live/Original/Live mit einer Sitzung, zwei getrennt ausstehende Joins, dieselbe
UID mit neuer Auswahlidentität, Berechtigungsentzug, gespeicherter Rücknahmefehler
und Schließen bei gleichzeitig wartenden Input-/Outputaufträgen. Ein reiner
Slint-Softwareadapter zeigt kein OS-Fenster; SDK-Rand und Berechtigung/Inventar
sind synthetisch. Keine CaptureStart-Anweisung, Aufnahme, native Audioausgabe,
CoreActor-Sitzung oder Apple-/Geräteabnahme. Nur cfg(test)-Code und Dokumentation.

33 unterschiedliche gezielte Rustfälle erfolgreich, darunter fünf neue;38
tatsächliche erfolgreiche Ausführungen A1/A2. A2 entfernt nur einen unbenutzten
Import und wiederholt die fünf betroffenen Fälle. Keine Fehler/Ignores; alle1114
alten Testnamen erhalten/1119 jetzt. Normale Windows-/Android-Binaries und132
Core-Eingaben weiterverwendet; Produktcode nach cfg(test)-Abzug bytegleich.
955 eingefrorene Eingaben, vier alte geändert/zwei neue/949 alte exakt; beide
Indizes zusätzlich nur ergänzt. Cargo.lock und geschützte Dateien unverändert.

Aktueller Ticketnachtrag,10.11.2026: TASK-0174 und0175 melden inzwischen tatsächliche
541-Dateien-Übernahme mit passendem Digest.174 meldet SDK-/ABI-/Plist-PASS, danach
Cargo-Cachefehler axum; einmaliger locked-Fetch endet17:25:02.887UTC mit Exit0,
der erneute Pflichtcheck läuft seit17:25:55.410UTC mit echter Rustkompilation.
Das aktualisiert den früheren Wiederverbindungsstand im eingefrorenen Prüfdokument;
noch kein Rust-/Slint-/device_probe-Gesamtpass. Nicht vom Parent remote nachgeprüft.
543-Dateien-Testnachtrag nur nach tatsächlichem Ende des eingefrorenen541-Laufs
übernehmen. Genau ein12387-Byte-Quellanhang bei174, dieselbe Hive-Referenz bei175;
Kommentare ohne neuen nativen Queueauftrag. Mac vor iOS seriell.

Nächste unabhängige Integration: tatsächlicher CoreActor-/Session-Lifecycle
statt direktem synthetischem freeze/verbundenen UI-Flags. Vor normalem iOS-Betrieb
zusätzlich Apple-Rust-/SDK-/Link prüfen, sichtbare Playbackverfügbarkeit verbinden
und ausdrücklichen listen-only-Ausgabefluss klären; main bleibt Metadaten-only.
Kamera/Video/Datei-/Mischsitzungsparität und reale Ordner-/Pixel8-/Edge-/Thermik-
Nachweise bleiben offen, bestehende Frage261 bleibt. Gesamtauftrag weiter Todo.
Abschluss: work/task155-ios-room-ui-verification.json.


### Tatsächliche CoreActor-Sitzung hinter iOS-Kandidaten-UI (TASK-0155, Fortsetzung268)

[Neue Integrationsfälle](ios-input.md#fortsetzung268-kandidaten-ui-mit-tatsächlichem-coreactor-und-raumidentität)
verwenden echte CoreActor-/Recorder-/Playback-/SessionClose-Pfade und die normalen
main-Callbacks/-Snapshots. Eigener Koordinator nur auf Loopback, eigene temporäre
Profile; keine manuell gesetzten Verbindungsflags oder direkter freeze. SDK und
ein stilles Live-PCM-Quantum bleiben synthetisch. Die echte Raumidentität und
gespeicherte Zugangsdaten bleiben bis zu beiden tatsächlichen Medienjoins
gesperrt; frische Wahl und nach Suspend/Resume ausdrückliches Lifecycle-
Acknowledgement sind nötig. Cancel-before-stop löst einen tatsächlichen Core-
Factorywait vor dem Sessionthreadjoin. Keine Originalaufnahme oder Geräteabnahme.

A2:19 unterschiedliche Fälle bestanden, drei neue und ein bestehender tatsächlicher
Core-Lifecycle-Fall; alle1119 alten Namen erhalten/1122 jetzt. A1 neuer Testhelfer
ohne Owner-Traitimport: E0599 vor dem Testbinary; Originalsnapshot/Logs erhalten,
nur Import und unbenutzten Glob korrigiert. Ein zu enger Zusatzfilter traf0,
anschließend derselbe vorhandene Lifecycle-Fall aus dem unveränderten A2-Binary
exakt einmal erfolgreich ausgeführt; keine Nulltreffer als Testpass gezählt.
Produktcode unverändert; alte fünf UI/Worker-Assertions erhalten und bestanden.
957 eingefrorene Eingaben, vier alte geändert/zwei neue/951 alte exakt; beide
Indizes zusätzlich nur ergänzt.523 übrige alte Rustdateien und132 Core-Eingaben,
normaler main/Slint/SDK-/Bridge-/Sessioncode und Cargo.lock exakt.

Neuer Apple-Befund: ursprünglicher Maclauf auf541 endet17:35:24.908UTC Exit101
wegen fehlendem CMake für opusic-sys;11 SDK-/ABI-Prüfungen und Plist gemeldet PASS.
Parent hat Abschlussstate/Log und aktuelle543 Quelldateien/6021840Bytes/Digest
1f3630384229640c9ca3352c74be54a412703c81038d0354f3d6aa7ec739d1a3 auf PRIDE
unabhängig lesend geprüft. CMake4.4.5 als begrenzte reversible Buildvoraussetzung
im eigenen tooling-Verzeichnis ausschließlich174 beauftragt; offizieller
Kitware-Assethash zusätzlich abgeglichen, keine System-/Profiländerung oder
weitere SDK-Freigabe. Noch kein bestätigter neuer Mac-/iOS-Gesamtbuild. Fremde
Compilerlast erhalten;174 vor175 seriell nach tatsächlich freier Grenze.
Vorzeitige automatische Reviewmeldungen werden ausdrücklich nicht als Done
akzeptiert. Beide Tickets und ihre vorhandenen Termine/Watches bleiben bestehen.

Notwendiger Testquelldelta10362Bytes genau einmal an174, Hive-Referenz geteilt
mit175: Basis543, danach545/6039379Bytes/Digest
74496ca6901eee7e70e7f9cd4f9de28feeb2f39cad676ed72f4b2149f3531e0c.
Keine Buildartefakte; eingefrorene laufende Quellen vor Übernahme erst tatsächlich
beenden. Normales iOS-main bleibt Metadaten-only, sichtbare Playbackverfügbarkeit,
ausdrückliche listen-only-Ausgabefreigabe und Apple-Rust-/SDK-/Link-/Geräteabnahme
weiter offen. Kamera/Video/Datei-/Mischparität und reale Ordner-/Pixel8-/Edge-/
Thermiknachweise bleiben, Frage261 unverändert. Gesamtauftrag weiter Todo.
Report: work/task155-ios-actor-ui-verification.json.


### Private iOS-Wiedergabe ohne Mikrofonabfrage (TASK-0155, Fortsetzung269)

[Adapter und Grenzen](ios-audio.md#fortsetzung269-private-empfangssession-ohne-mikrofonfreigabe):
separater ausdrücklicher Playback/Default/Optionen0-Vertrag für native Session,
Keeper und bestehende Worker/main-Brücke. Kein Mikrofonstatus, Eingangs-/Inventar-/
Präferenzaufruf, kein Input-Access und keine Live-/Original-Sourcefactory. Reine
Konstruktion aktiviert nichts. Bestehende Backends müssen den Empfangsvertrag
extra unterstützen; gemeinsame Prozess-/Route-/Lifecycle-/Join-/Quarantänegrenzen
bleiben bestehen. Pause wartet tatsächlichen Workerjoin und bestätigte Queue-
Rücknahme; ein neuer ausdrücklicher Wunsch bekommt einen frischen Besitzer.
Rücknahmefehler oder verlorene Quittung erlauben keine automatische Wiederholung.

A1:136 unterschiedliche gezielte Rustfälle bestanden,13 neue,0Fehler/0Ignores.
Alle1122 alten Namen erhalten/1135 jetzt. Vier Windows-Cargo-Kommandos sowie
AndroidARM64 mit16KiB-LOAD erster Versuch Exit0; seriell/offline/locked/Jobs2.
Androidbinary nach tatsächlichem Neubau bytegleich zum bisherigen Pin. Der neue
Testbackend panikt bei jedem Mikrofonaufruf; echte Playbackworker und Joins mit
synthetischem Output bestanden. Alte Session-/Quellen-/Duplex-Assertions erhalten.
Keine normale App, reale Sensoren/Ausgabe, Originalaufnahme, Apple-/Simulator-
oder Geräteausführung.959 eingefrorene Eingaben:elf alte geändert,zwei neue,946
alte exakt; beide Indizes zusätzlich nur ergänzt.519 andere alte Rustdateien,132
Core-Eingaben, main/Slint/Scope-/Roomfactory/AudioQueue-FFI und Cargo.lock exakt.

Native Playback-Kategorie und SDK-Fixture sind vorbereitet; sichtbarer flüchtiger
Raumconsent, Empfangs-Room-Lebensdauer und Playbackanzeige müssen noch gemeinsam
angebunden werden. Normales iOS-main bleibt Metadaten-only, capture-gebundene
Roomfactory lehnt fehlenden Eingang weiter ab. Kein Default-Eingang/Fallback.
Apple-Rust-/SDK-/Linkabnahme bleibt ausstehend. PRIDE-CMake bereits bereit; fremder
Producer48979/Cargo58269/mac-native52 hält laut174/175 die globale Compilergrenze.
Termine17418:50:30UTC und17518:51UTC sowie Watches erhalten,174 vor175 seriell.

Quelldelta33692Bytes genau einmal bei174, dieselbe Hive-Referenz bei175:Basis545,
danach547/6060864Bytes/Digestaec4108c398201345cd959510122b3d53f379ab1f03fd9443729b3a821201eae.
Originalreceipts, Kommentartexte und Hivebytes exakt geprüft, keine Buildartefakte
oder Dokumentduplikate. Laufende Quellen vor Übernahme erst tatsächlich beenden.
Weitere Kamera/Video/Datei-/Mischparität und reale Ordner-/Pixel8-/Edge-/Thermik-
Nachweise bleiben, Frage261 unverändert. Gesamtauftrag weiter Todo.
Report: work/task155-ios-listen-verification.json.


### Flüchtiger iOS-Empfangsconsent (TASK-0155, Fortsetzung270)

Der getrennte Kandidat bietet [Empfang ohne Mikrofon](ios-audio.md#fortsetzung270-empfangsfreigabe-pro-raum) mit eigener ausdrücklicher Freigabe pro Raum. Keine Eingangszeile/Source-Spec, Capture und Empfang exklusiv, gleiche Native-/Brückenbesitzer. UI-Zulassung kommt aus genau dem gebundenen Output-Ticket. Mikrofonstatusverlust widerruft keine reine Ausgabewahl. Recorder/Consent und tatsächliche Raum-/Profilleases bleiben bis zum tatsächlichen Ausgabejoin und bestätigtem Queue-Ende erhalten. Unbestätigter Abbau entsperrt nichts. Nach Raumende braucht Empfang eine neue ausdrückliche Wahl; alte Backendkopien erhalten keine spätere Freigabe.

A3:160 unterschiedliche gezielte Fälle bestanden,8 neu;121 iOS-Fälle,10 Sessionhooks,21 Quellenfälle und21 Worker-Filterausführungen.13 Erfolge überschneiden sich im Workerfilter, deshalb173 tatsächliche erfolgreiche Ausführungen/160 unterschiedliche. Sieben unveränderte explizite eigene Fenster-/Mischsitzungsprüfungen ignoriert und nicht als bestanden gezählt. A2 hatte dieselben160 unterschiedlichen/173 erfolgreichen Fälle, aber anschließend fehlende Plattformguards im normalen Windows-Build. A1 scheiterte vor dem Testbinary am Rückgabetyp des neuen Core-Testhelfers. Fehlerstände/Logs und A2-Binary erhalten; nur Testhelfer und danach iOS-Plattformguard korrigiert.346 erfolgreiche Ausführungen insgesamt,0 Laufzeitfehler,2 Compilerfehlversuche.12 Cargo-Kommandos/10 Exit0/2 Exit101, seriell/offline/locked/Jobs2/debug0/incremental0. Aktueller normaler Windows-Build und AndroidARM64/16KiB erfolgreich. Alle1135 alten Testnamen erhalten,1143 jetzt.

Drei neue Software-Slint-Fälle, darunter tatsächlicher CoreActor mit eigenem Loopback-Koordinator, produktiven Recorder-/Playbackfactories, belegtem Dateilock und unveränderten gespeicherten Raum-/Teilnehmerdaten. Blockierter tatsächlicher Ausgabejoin hält den Raum; Wiederöffnung ohne neue Wahl erhält keine Wiedergabezulassung. Erst frischer Klick erlaubt Resume mit gleicher Identität. Kein Mikrofon-Backendaufruf; synthetische SDK-/Queuegrenzen. Normales iOS-main bleibt unverändert Metadaten-only bis aktuelle Apple-Rust-/SDK-/Linkbefunde geprüft sind. Keine normale App, realen Sensoren/Ausgabe, Originalmedien oder Apple-/Geräteausführung.

961 eingefrorene Eingaben:18 alte geändert,zwei neue,941 alte exakt; diese beiden Indizes zusätzlich nur ergänzt. Hauptprogramm,132 Core-Eingaben und native Session-/AudioQueue-/Brückenregistrierung unverändert. Genau ein kleiner Quelldelta für bestehende Apple-Untertickets, keine Buildartefakte. Apple-Prüfungen bleiben seriell hinter fremder Compilerlast mit Watches/Terminen. Gesamtauftrag bleibt Todo; echte Ordner-/Pixel8-/Edge-/Thermikabnahme aus Frage261 sowie weitere native Medienparität offen. Report: work/task155-ios-consent-verification.json.


### iOS-Empfang nach widerrufener Raumfreigabe sperren (TASK-0155, Fortsetzung271)

Der getrennte Kandidat prüft [vor Anzeige und Einschalten](ios-audio.md#fortsetzung271-widerrufene-raumfreigabe-auch-in-der-oberfläche-sperren) dieselbe aktuelle, unveränderliche Raum-/Lifecycle-Freigabe wie der Backend-Einstieg. Der bisher zwischengespeicherte Zulassungswert konnte nach kurzem Scene-Wechsel oder ausdrücklichem Widerruf eine alte Verfügbarkeit anzeigen. Prüfung ohne SDK/Join außerhalb des Controlmutex; beim Anwenden werden Raumidentität und Shutdown erneut geprüft. Stummschalten bleibt möglich, keine Übernahme einer späteren Raumfreigabe.

A1 reproduzierte den Laufzeitfehler mit genau einem neuen Test: Compiler erfolgreich, Test Exit101; eigene Worker vor der erwarteten Assertion tatsächlich beendet. Quellstand, Unitbinary und Log erhalten. Danach drei Produktionsdateien korrigiert. A2:155 unterschiedliche gezielte Fälle/155 tatsächliche erfolgreiche Ausführungen, drei neue und null ignorierte;124 iOS-Fälle,10 Sessionhooks,13 Raum-Ausgabefälle,8 reine Workerfälle. Der Workerfilter schließt das früher überlappende source_choices-Modul ausdrücklich aus. Alle1143 alten Testnamen bleiben erhalten,1146 jetzt. Insgesamt sieben Cargo-Kommandos: sechs Exit0 und ein erwarteter roter Laufzeittest, null Compilerfehler. Windowsnormal und AndroidARM64/16KiB erfolgreich, seriell/offline/locked/Jobs2/debug0/incremental0.

Zwei neue Software-Slint-Regressionen prüfen widerrufene Anzeige und erzwungenen Einschaltcallback. Der neue tatsächliche CoreActor-Fall durchläuft einen schnellen Scene-Wechsel mit blockiertem Ausgabeende: gespeicherte Raum-/Teilnehmerbytes und Dateilock bleiben bis zum tatsächlichen Join erhalten. Danach neue Empfangswahl und ausdrückliche Lifecycle-Bestätigung vor Resume derselben Identität; Ausgabe bleibt bis zum Klick stumm. Insgesamt fünf vorhandene/neue CoreActor-Fälle mit produktiven Recorder-/Playbackfactories und eigenen Loopback-Koordinatoren in dieser Auswahl ausgeführt. Synthetische SDK-/Queuegrenzen, Mikrofonaufrufe verboten; kein Apple-/Gerätepass.

961 eingefrorene Eingaben: sechs bisherige geändert,955 exakt, keine neue Datei. Alte Testassertionen unverändert, diese beiden Indizes zusätzlich nur ergänzt. Hauptprogramm, Slint,132 Core-Eingaben, native Session-/AudioQueue-/Brückencode und Cargo.lock unverändert. Normales iOS-main bleibt Metadaten-only. Ein kleiner Quelldelta mit vier bestehenden Rustdateien an die vorhandenen Apple-Untertickets, keine Buildartefakte. Apple-Checks bleiben hinter der tatsächlichen fremden Matrix seriell; Watches und Termine stehen in den Untertickets. Kamera-/Medienparität und reale Ordner-/Pixel8-/Edge-/Thermikabnahme aus Frage261 bleiben offen. Gesamtauftrag Todo. Report: work/task155-ios-receive-life-verification.json.


### Privater iOS-Livekameraadapter (TASK-0155, Fortsetzung272)

Der [private Livekamera-Einstieg](ios-camera.md) verwendet den bestehenden begrenzten AVFoundation-Owner und Source/Control-Pfad. Exakte ausdrückliche UID, flüchtiger Wahl-/Lifecycle-Token, drei NV12-Puffer, Prüfung vor und nach Bildkopie. Vorbereitung startet nichts. Widerruf beendet keine alte Registrierung ohne bestätigtes Stop/Delegate-Drain/Threadjoin; unsicheres Ende bleibt quarantänisiert. Keine neue Wahl kann alte Factorykopien reaktivieren.

Der iOS-SDK-Pfad fordert keine Berechtigung an und liest keinen Mikrofonstatus. Vor DeviceInput müssen Kamerazwecktext und bereits erteilte Video-Erlaubnis vorliegen; nur Video-Gerät, genaue gesperrte NV12-Auflösung/Rate. Gemeinsame Audiosession mit abgeschalteter automatischer Konfiguration, InputPriority und fest gebundener ungespiegelter Rotation0-Verbindung. Keine Audio-Session-Kategorie/Route geändert. Uhr-/Farbpfad hält CoreFoundation-Objekte direkt; iOS braucht dafür keinen macOS-VideoToolbox-Encoder. Schon gesperrtes objc2-core-foundation0.3.2 im iOS-Target deklariert, vollständiges Cargo.lock exakt.

97 unterschiedliche gezielte Rustfälle/97 erfolgreiche Ausführungen:10 neue iOS-Kamerafälle,71 bestehende Apple-Kamera-/Clock-/Farb-/Live-/Originalfälle,10 Sourcefälle,6 Kamera-Workerfälle;0 ignoriert/0 Überschneidungen. Alle1146 alten Namen erhalten/1156 jetzt. Tatsächliche Rust-Source-/Ownerthreads, Puffer, Beobachter und Joins mit synthetischer Registrierung. Windowsnormal und AndroidARM64/16KiB erfolgreich, seriell/offline/locked/Jobs2/debug0/incremental0. A1 scheiterte vor Testbinary an Debug-Anforderung einer neuen assert_eq-Assertion; Quellen und Logs erhalten. A2 korrigiert diese Testassertion, unbenutzten Import und genauen Getter der neuen SDK-Fixture. Sieben Cargo-Kommandos/6 Exit0/1 Compilerfehler/0 Laufzeitfehler. Vier vorhandene iOS-Buildskript-Tests und Bash-Syntax erfolgreich; lokaler Protokollparser erwartete zunächst TAP statt Node-Spec, Originalprotokoll danach korrekt ausgewertet ohne Testwiederholung.

967 eingefrorene Eingaben:10 bisherige geändert,6 neue,951 alte exakt; beide Indizes zusätzlich nur ergänzt. Alte Testassertionen erhalten, nur ein Callback-Konstruktorargument angepasst.524 übrige alte Rustdateien und132 Core-Eingaben exakt. Normales main, DeviceUi, Slint, Audio-Session-/Brückencode, Videoencoder und Originalworker unverändert. Neuer iOS-SDK-Compilevertrag tests/ios-camera-source/abi.m neben Lifecycle-ABI im vorhandenen --check-Pfad; noch nicht gegen Apple-SDK ausgeführt. Ein kleiner Quelldelta an bestehende Apple-Untertickets, keine Buildartefakte.

Normales iOS-main und Kamerafactories bleiben Metadaten-only bzw. gesperrt. Aktuelle Apple-SDK-/Rust-/Linkabnahme, ausdrückliche Kamera-Berechtigungs-/Inventar-/Raum-UI, durchgängige VideoToolbox-/Originalspuranbindung, Orientierungsdarstellung und reale gemischte Sitzungen bleiben offen. Keine normale App, Sensor-/Originalaufnahme, Signierung oder Geräteausführung. Reale Ordner-/Pixel8-/Edge-/Thermiknachweise weiter Frage261; Gesamtauftrag Todo. Report: work/task155-ios-camera-live-verification.json.


### Private iOS-Kamerafreigabe und Metadatenwahl (TASK-0155, Fortsetzung273)

Die [private Kamera-UI](ios-camera.md#fortsetzung273-private-freigabe-kameraliste-und-auswahl) bindet erst auf ausdrücklichen Aufruf. Normales main deklariert nur das private Modul und bindet es nicht. Gemeinsamer vorhandener iOS-Medienbroker für Kamera-/Mikrofonfragen; tatsächliche OS-Antwort beendet den Platz auch nach UI-Ende. Callback-BOOL ersetzt keinen aktuellen Status. Genaue App-/Executable-, Zwecktext- und Videostatuspolitik. Einmaliges begrenztes Discovery-Inventar ohne DeviceInput, CaptureSession, Formatlock, Audio-Session-Aufruf oder Timer. Keine Defaultwahl. Nur eine aktuelle eindeutige Liste kann eine inerte private Kamerawahl liefern. Neuabfrage, Widerruf, Scene-Wechsel oder UI-Ende entwertet alte Wahlen samt Factorykopien; Stop/Drain/Join bleiben nötig.

Final A2:168 unterschiedliche Rustfälle/168 Erfolge:12 neue Software-Slint-UI-Fälle,11 iOS-Sourcefälle (1 neu),124 vorhandene iOS-Audiofälle und21 Quellenwahlfälle. Alle1156 alten Namen erhalten/1169 jetzt. Sieben vorhandene ausdrücklich zu startende Screen-/Web-/Original-Prozessläufe blieben ignoriert; keine Ausführung/Erfolg daraus. A1 kompilierte erfolgreich, neuer Testaufbau registrierte Slints globalen Event-Proxy mehrfach:2 Erfolge/10 Setupfehler. Quellen/Binary/Logs erhalten. A2 repariert nur diesen neuen Testaufbau; alle Produktquellen A1/A2 exakt. Sieben Cargo-Kommandos gesamt/6 Exit0/1 fehlgeschlagener Testlauf/0 Compilerfehler. Insgesamt170 erfolgreiche Rustausführungen einschließlich der zwei A1-Wiederholungen;168 verschiedene erfolgreiche Fälle. Windowsnormal und AndroidARM64/16KiB erfolgreich; seriell/offline/locked/Jobs2/debug0/incremental0. Vier iOS-Buildskript-Tests und Bash-Syntax bestanden, keine Testwiederholung zur Protokollierung.

970 eingefrorene Eingaben:9 alte geändert,3 neue,958 alte exakt; beide Indizes zusätzlich nur ergänzt. Alte Testassertionen,530 andere Rustdateien und132 Core-Eingaben exakt. Main-Bindungen, DeviceUi, Quellenwahl-/Raumfreeze, native Audio-Session-/Brückencode, Videoencoder und Originalworker unverändert. Cargo.toml und vollständiges Cargo.lock exakt. Erweiterte iOS-Kamera-SDK-Fixture für Frageblock und Discovery ist vorbereitet, noch nicht gegen Apple-SDK ausgeführt. Ein43806-Byte-Quellnachtrag genau einmal bei174#54, gleiche Hive-Referenz bei175#49. Keine Dokumentduplikate/Medien/Secrets/Buildartefakte.

Sichtbare Kamera-Raumquellenwahl/-Freeze, VideoToolbox-/Originalspuranbindung, Orientierung und aktuelle Apple-/Geräteabnahme bleiben offen. Normales iOS-main bleibt Metadaten-only. Reale Ordner-/Pixel8-/Edge-/Thermiknachweise bleiben an bestehender Frage261. Nächste unabhängige Arbeit: private Kamerawahl unveränderlich an genau eine Raumöffnung, aktuelle Lifecycle-Freigabe und tatsächliche Workerenden binden; danach vollständiger Video-/Originalpfad. Gesamtauftrag Todo, kein Review/Done. Report: work/task155-ios-camera-choice-verification.json.


### Private iOS-Kameraquellen pro Raum (TASK-0155, Fortsetzung274)

Die [separat bindbare Kameraauswahl](ios-camera.md#fortsetzung274-kameraauswahl-und-einmalige-raumfreigabe) erhält bestehende Mikrofon-/Empfangsfreigaben. Erst eine aktuelle ausdrückliche Wahl kann genau eine Kamera ergänzen oder ersetzen. Binden und freeze sind rein Rust. Eine Wahl wird durch freeze genau einmal an einen unveränderlichen Raumtoken gebunden. Raumende sperrt alle alten Factorykopien; dieselbe UID verlangt neue ausdrückliche Wahl und Livefreigabe. Die UI zeigt veraltete Wahl/Live-Verfügbarkeit und erlaubt nach Widerruf kein erneutes Einschalten. SDK-Statuslesungen und reentrantes Schließen bleiben außerhalb des gemeinsamen Auswahlmutex. Der tatsächliche Source-/Ownerpfad prüft den Raumtoken vor/nach Start und Bildkopie; alter Prozessplatz erst nach bestätigtem Stop/Drain und tatsächlichem Threadjoin frei. Originalvideo bleibt nicht verfügbar, normales iOS-main weiterhin Metadaten-only.

181 unterschiedliche gezielte Rustfälle/181 Erfolge:20 Kamera-UI-,14 iOS-Kamera-Source-,125 iOS-Audio-,21 Quellenwahlfälle und1 portable Mac-Securityfälle. Zwölf neue Fälle:8 Software-Slint-Raum-/Widerrufs-/Auswahlfälle,3 tatsächliche Kamera-Source-/Ownerfälle und1 vorhandene tatsächliche Audio-/Playback-Worker integrierender Fall. Alle1169 alten Namen erhalten/1181 jetzt. Sieben bestehende ausdrücklich zu startende Screen-/Web-/Original-Prozessläufe bleiben ignoriert. A1 scheiterte vor Testbinary an zwei bestehenden synthetischen Choice-Literalen ohne neues optionales Feld; Fehlstand und Logs erhalten. A2 ergänzt ios_camera=None in diesen zwei Literalen;20 UI-/14 Source-/124 Audiofälle bestanden, ein neuer Audiofall erwartete nach vollständig bestätigtem Raum-/Input-/Outputende fälschlich noch null Deaktivierungen. Fehlstand samt Binary/Logs erhalten. A3 korrigiert ausschließlich diese neue Assertion auf genau eine abgeschlossene Deaktivierung und prüft, dass spätere Kamera-/Mikrofonentfernung sie nicht wiederholt. Alte Assertions und sämtliche Produktquellen A1/A2/A3 exakt. Elf Cargo-Kommandos gesamt/9 Exit0/1 Compilerfehler/1 fehlgeschlagener Testlauf. Insgesamt339 erfolgreiche Ausführungen einschließlich158 A2-Wiederholungen;181 verschiedene erfolgreiche Fälle. Windowsnormal und AndroidARM64/16KiB erfolgreich; seriell/offline/locked/Jobs2/debug0/incremental0. Unveränderte Buildskripttests wurden mit ihren vier vorherigen Pässen übernommen, nicht erneut ausgeführt.

973 eingefrorene Eingaben:11 alte geändert,3 neue,959 alte exakt; beide Indizes zusätzlich nur ergänzt. Alte Assertions und132 Core-Eingaben exakt. Main, DeviceUi, native Audio-Session-/Brückencode, Videoencoder/-Originalworker, alle Manifeste und vollständiges Cargo.lock unverändert. Enger Mac-CFDictionary-Typborrow aus tatsächlichem Apple-Compilerbefund exakt übernommen; portable Policyläufe ersetzen dessen tatsächlichen Mac-Rebuild nicht.

Fehlende transitive portable Testquellen aus eingefrorenem Stand273 wurden einmalig als100721-Byte-Quelldelta an174#60 geliefert, bei175#52 nur referenziert. Beide Apple-Tasks bestätigten595 Quellen plus exakt akzeptiertem CF-Diff/6657922Bytes/Digest6785edf09459c2a90b62dd067923574d87768234b91460c0be2a002d333062b9. Aktuelle Raumänderung als weiterer kleiner Quelldelta auf genau dieser Basis, danach598 Dateien; keine Buildartefakte angehängt.

Tatsächliche iOS-Prüfung auf Stand273: vier SDK-/ABI-Syntaxprüfungen und vier unsignierte Fixture-Links erfolgreich; Rustcheck erreicht gesperrtes nix0.31.3 und scheitert an zwei macOS-exklusiven libc-Konstanten. Eigener enger cfg-Vorschlag wird im bestehenden175-Ticket isoliert untersucht; gemeinsame Registry und Lock bleiben unverändert. Mac595-Abschnitt tatsächlich beendet:804 verschiedene Fälle/791 Erfolge/13 Screenfehler; normaler ARM64-Client und device_probe gebaut/gelinkt. Ein isolierter Fall belegt einen erst nach bereits präsentierten Bildern eingereichten früheren Stop. H::begin/H::emit verwenden feste5ms-Schlafzeiten, Plans::window ein vorab kurzes Raumfenster. Autoritative Fixturechronologiekorrektur ist nächster erster Eltern-Arbeitsschritt; noch kein Fix für die13 Fälle. Folgende iOS-Prüfung besitzt den nächsten gesamten Slot, mit eingefrorenen Quellen und isoliertem nix-Vorschlag. Ergebnisse und Versionen stehen im Ticket und Veröffentlichungskontext. Kein Rust-App-/Gerätepass aus Fixture-Links.

Nächste unabhängige Umsetzung: die13 Mac-Screenfehler einzeln unterscheiden und belastbare Fixture-Capture-/Stopchronologie herstellen, produktive Zeitprüfung und Assertions erhalten; außerdem isolierte iOS-nix-Prüfung einarbeiten. Danach iOS-VideoToolbox-/Originalvideopfad sowie Orientierung verbinden. Reale Ordner-/Pixel8-/Edge-/Thermiknachweise bleiben an bestehender Frage261. Gesamtauftrag Todo, kein Review/Done. Report: work/task155-ios-camera-room-verification.json.


### Screen-Fixturechronologie nach tatsächlicher Mac-Diagnose (TASK-0155, Fortsetzung275)

Die 13 in174/Root382 genau benannten Screen-Fehler auf der eingefrorenen595+CF-Quelle wurden anhand ihrer autoritativen ENVY-Fixtures korrigiert. Erfolgreiche Original-/Observer-/Raumtests behalten einen noch zukünftigen geplanten Stopp; ist er nach asynchroner Vorbereitung, Capture oder Codecverarbeitung bereits verstrichen, wird ein authentischer Stopp mit der aktuellen lokalen SessionClock und derselben unveränderlichen Start-/Affine-Mapping-Identität ausgestellt. H::emit wartet auf tatsächliche Entnahme der geordneten Originalqueue anstelle eines festen5ms-Schlafs. Diese ausschließlich cfg(test)-Quittung beweist keine erfolgreiche Konvertierung, Observer-Rückkehr, Kodierung oder Stop/Drain/Join. Der vorhandene echte Source-/Writer-/Archivpfad bleibt zuständig.

Die beiden vorhandenen absichtlich rückdatierten Stopptests behalten ausdrücklich den alten geplanten Stopp und erwarten weiterhin Fehler/Partial. Sämtliche bisherigen Assertionausdrücke und1181 Testnamen erhalten. Produktive Delivery::limit, Zeit-/Reihenfolge-/Freshness-/Hold-Grenzen, Worker und SDK-Code unverändert; kein Timeout erhöht oder Test deaktiviert. Zwei neue Tests verzögern absichtlich220ms bis nach dem alten180ms-Stopp, liefern weitere Aufnahmen und prüfen erfolgreichen authentischen Stopp mit derselben Startidentität, echte Writer-/Archivvollständigkeit und tatsächliche Quellbeendigung.

Final A4: gesamter portabler macos_screen::-Satz350 verschiedene Fälle/350 Erfolge; drei vorhandene explizite Windows-Web/native-Prozessläufe bleiben ignoriert. Alle13 bisherigen Mac-Fehlernamen bestehen portabel, dies ist noch keine erneute Mac-SDK-Abnahme. Inventar1183 statt1181. A1 hatte347 Erfolge/3 Fehler: ein zusätzliches volles zukünftiges Stoppfenster erzeugte zulässige gehaltene Bilder gegenüber zwei bestehenden festen Bildzahlen sowie fehlende Kameradeckung im gemischten Raumtest. Originale A1-Quellen, Binary und Logs erhalten. A2 entfernt dieses zusätzliche Zeitfenster in den beiden erfolgreichen Fixture-Helfern:349 Erfolge, ein verbleibender Fehler im statischen Test, der ausdrücklich einen noch zukünftigen SDK-Stopp verlangt. Auch A2-Quelle/Binary/Logs erhalten. A3 ergänzt allein dafür eine explizite180ms-Vorlaufoption im Testhelfer; normale erfolgreiche Stopps ohne extra Zukunftsspanne. Alte Assertions unverändert. A3 bestand alle13 ursprünglichen Macfehler und beide neuen Verzögerungsfälle, hatte jedoch346 Erfolge/4 andere Fehler in unveränderten Writer-/Peerfällen. Alle vier mit exakt demselben A3-Binary einzeln geprüft:3 bestanden, einer reproduzierte1000001µs durch getrennt gerundete Endpunkte eines nominellen1s-Fensters. A4 ändert allein diese bestehende Besitz-/Join-Fixture auf750ms und prüft explizit die unveränderte1s-Grenze; alle alten Assertions erhalten. Finaler vollständiger Lauf seriell mit einem Testthread; keine Zeitgrenze erhöht. Vier tatsächliche Cargo-Kommandos, final Exit0, dazu4 isolierte A3-Fälle/3 Erfolge/1 reproduzierter Fehler; insgesamt1395 erfolgreiche Testausführungen/350 unterschiedliche Fälle. Ein vorheriger A2-Wrapperstart endete vor Cargo, weil der laufende Freeze-Helfer die Snapshotdatei noch nicht fertiggestellt hatte; erst nach dessen tatsächlichem Ende wurde der eine A2-Cargolauf gestartet.

Fünf geänderte alte Test-/cfg(test)-Dateien, keine neuen Quelldateien;968 von973 bisherigen Eingaben und alle132 Core-Eingaben exakt. Nach Entfernen des vollständig cfg(test)-geschützten Queue-Helfers ist frame.rs produktiv bytegleich. Windowsnormal/AndroidARM64/16KiB und Core stammen unverändert aus274, hier nicht erneut gebaut oder ausgeführt. Quelle als genau ein kleiner gzip-Delta für bestehende Apple-Tickets: erst den274-Raumdelta595+CF→598 und nach tatsächlichem gesamten175-Phasenende diesen fünf Dateien umfassenden598→598-Fix übernehmen. Keine laufenden Quellen mutieren und kein Mac-Rebuild in Prozesslücken.

175 hat inzwischen zwei echte iOS-Rustchecks mit isoliertem, vollständig dokumentiertem nix-A2-cfg-Fix sowie zwei engen App-Modulpfad-/UIWindowScene-Typkorrekturen bestanden. Beide echten unsignierten Rust-App-Links für Device und Simulator bestanden; ganze175-Phase completed22:20:23.501UTC. Ausgaben als arm64-Mach-O mit IOS/IOSSIMULATOR/MinOS17.0/SDK27.2 und fehlender Signatur geprüft, niemals gestartet. Gilt ausschließlich für die595-Kandidatenkopie mit isoliertem nix-A2 und zwei Appfixes. Beide Kinder haben anschließend den598-Raumstand exakt übernommen; aktueller598-Rust-/Linkpass fehlt weiterhin. Diese eigenen Kind-Fixes sind noch nicht in ENVY übernommen; unveränderte Registry/Manifeste/Resolvegraph/Cargo.lock sind belegt. Normales iOS-main bleibt Metadaten-only; Originalvideo/VideoToolbox und Orientierung weiter offen. Physische Ordner-/Pixel8-/Edge-/Thermiknachweise bleiben bei bestehender Frage261. Gesamtauftrag Todo mit konkreter unabhängiger Fortsetzung, kein Review/Done. Report: work/task155-macos-fixture-chrono-verification.json.


### Reproduzierbarer iOS-nix-/Buildweg (TASK-0155, Fortsetzung 276)

Die zwei bereits auf PRIDE/595 tatsächlich geprüften Appfixes sind jetzt in der Elternquelle integriert: expliziter vorhandener playback_macos/ios.rs-Modulpfad und ptr::eq::<UIWindowScene>. Playback-Nachherpin exakt wie Root385; Scene entspricht nach unabhängig erneut ausgeführtem rustfmt exakt dessen erhaltenem Nachherstand. Beide Änderungen betreffen nur iOS. Normales iOS-main bleibt Metadaten-only; Originalvideo/VideoToolbox und Orientierung sind weiterhin offen.

Der neue native-ios-nix.mjs prüft das vorhandene gelockte nix-0.31.3.crate gegen SHA256, validiert begrenzte Tarbytes und alle 126 Dateien und erzeugt ausschließlich eine eigene private Kopie. Genau fünf zuvor dokumentierte Apple→macOS-cfg-Gates in zwei Dateien ändern sich; die übrigen 124 Dateien und das Manifest bleiben exakt. Ein eigenes Cargo-paths-Override bindet diese Quelle ein. Kein Registry-/globaler Config-/Manifest-/Versions-/Lockeingriff oder Download. Vorhandene private Outputs werden nur nach vollständiger Byteprüfung wiederverwendet; Lock/Quellen/Config werden nach Cargo erneut geprüft. Das vorhandene Buildscript nutzt diesen Weg für locked/offline check und für cargo rustc mit -Wl,-no_adhoc_codesign. Mac-/SDK-/Target-/CODE_SIGNING_ALLOWED=NO-Guards bleiben erhalten.

Final zwölf Nodefälle bestanden: sechs echte Archiv-/Privatquellenfälle, zwei ausdrücklich synthetische Mac-Tool-Builderintegrationen und vier alte unveränderte Testkörper/Assertions. A1 bestand zehn Fälle vor den zwei neuen Integrationen; A2 hatte zwei reine Harnessfehler beim synthetischen uname/PATH-Setup, A3 einen beim Windows- statt POSIX-Xcode-Ausgabepfad. Negative Quellen/Logs erhalten, echte Guards unverändert; final 12/12 und insgesamt 43 erfolgreiche Ausführungen. Zwei echte Cargo-metadata-Kommandos locked/offline Exit0 wählen die private nix-Quelle; vollständiger 512-Paketgraph nach ausschließlich nix-Ursprungs-URI/source/Dateipfad-Normalisierung exakt. Alle anderen Metadatenfelder/Versionen/Dependencies/Features/Resolvegraph unverändert. Archiv und 126 originale Registrydateien sowie vollständiges Cargo.lock exakt. Kein Rust-/Apple-SDK-/Linklauf auf ENVY; die synthetischen Builderfälle sind kein Applepass.

975 eingefrorene Eingaben: fünf alte Dateien geändert, zwei neue Scripts, 968 alte/539 alte Rustdateien und sämtliche 132 Core-Eingaben exakt. Alle alten Main-/Manifest-/Lock-/Workerpfade erhalten; normale Windows-/Android-/Core-/Unitnachweise aus 275/274 mit Herkunft übernommen, hier nicht neu gebaut oder ausgeführt. Quellen einmalig als 16940-Byte-gzip bei 174, für 175 nur derselbe Hiveverweis. Basis ausdrücklich autoritative 275/A4-Quelle 598/6694357 Bytes/Digest 582c7d2d666f0592b51d72ab3c9c59b7cb052b5eb26d115c140f7fffbd4fbe96, danach 601/6721463 Bytes/Digest b98fb7995dae17b9c06a355f9d5aae6866514850610e738ccf29559f95ef0e7d. Nicht die separate iOS-Appfix-Overlaybasis patchen; beide Fixes bereits enthalten. Alle 595 übrigen Kinderdateien/alte Dokpins exakt. Import erst nach tatsächlichem ganzen Macende in separater erhaltener Quelle.

Neuer tatsächlicher Macbefund Root393: erster Pflichtbefehl auf 598 Ende 23:24:36.139 UTC/Exit101, Testbinary und elf SDK-/ABI-/plist-Fixtures bestanden. Erste fünf Gruppen 84/84, gesamter Screen-Satz 346/350 bestanden und vier Fehler: statischer Originalfall meldet zwei statt eines Bildes; drei Actor-Handoff-/Destruktorfälle Partial statt Saved. Zwölf der dreizehn früheren Fehler nun erfolgreich. Normaler Client+Probe anschließend Ende 23:26:22.421 UTC/Exit0; nie gestartet. Negative Originale/Binary/Quellpins erhalten. Neun abgeschnittene Filter und vier isolierte Prüfungen werden noch seriell nachgeholt, daher weiterhin ganze Macreservierung; kein Gesamtpass oder Freigabe aus Prozesslücken. Diese tatsächlichen Befunde gehen dem alten portablen 350-Pass für die Macabnahme vor. Danach Fehlerursachen anhand der Originale klären und autoritative Elternkorrekturen prüfen; die neue 601-iOS-Pipeline benötigt weiterhin echte Device-/Simulatorchecks und unsignierte Links. Physische ENVY-/Pixel8-/Edge-/Thermiknachweise bleiben in Frage261. Gesamtauftrag Todo, kein Review/Done/Archiv. Report: work/task155-ios-build-repair-verification.json.


### Belegte Screen-Fixturegrenzen nach vollständigem Macbefund (TASK-0155, Fortsetzung 277)

Der tatsächliche275-Maclauf auf598 ist vollständig beendet:15 Originalfilter/806 Fälle/802pass/4fail, elf SDK-/ABI-/plist-Fixtures und normaler Client+Probe-Link erfolgreich. Alle vier Fehler bestanden anschließend einmal einzeln auf demselben unveränderten negativen Binary; der vollständige Negativlauf bleibt gültig. Ganze Macphase endete23:30:37.028UTC. Beide Kinder haben danach276 exakt zu601 übernommen.175 hat inzwischen die vollständige unveränderte iOS276-Pipeline tatsächlich abgeschlossen00:08:26.723UTC: Device--check23:51:16.076UTC, Simulator--check23:55:24.120UTC, Device-Link00:01:18.739UTC, Simulator-Link00:08:25.491UTC, alle vier Exit0. Beide Xcode-/lipo- und Cargo-Ausgaben arm64-Mach-O/korrekt IOS oder IOSSIMULATOR/minos17.0/sdk27.2/tatsächlich unsigniert geprüft, niemals gestartet. Quelle601, Registryoriginal/private nix-Quellen/Archiv/Lock/Config exakt; Dep-info beider Targets bestätigt tatsächlich private nix-Quelle. Ganze Freigabe an174, globale Liste00:10:53UTC leer. Keine neue Freigabe aus späteren Prozesslücken ableiten. Getestete601-Quelle bleibt erhalten, neuer602-Teststand separat; normale iOS-App-/SDK-/Buildpfade bytegleich, kein unveränderter iOS-Neubau allein für diesen cfg(test)-Import.

Gezielter eingefrorener Negativstand A1 auf ENVY: drei neue Fälle, zwei erwartete Fehler und ein bestandener negativer Fall. Nach720ms Mainpause liefert die statische Einzelakquisition zwei gültige500ms-Präsentationsabschnitte statt der festen Erwartung eines Bildes. Der echte Actorregressionspfad wartet auf tatsächlich kodierte Präsentation jenseits des alten240ms-Stoppfensters, sendet dann diesen alten Stopp und erhält konkret „macOS-Bildschirmzeit nicht bestätigt“/Partial statt Saved. Der folgende Pump-Join-Unwrap ist ein Folgefehler. Keine Ursache allein aus isoliertem Macerfolg behauptet. Der spätere rein lesende Originalaudit Root397 bestätigt ausdrücklich fehlende Recorder-reason/status.error/Completion.issues und Fixture-/PTS-/Stoppzeitwerte in allen drei ursprünglichen Macfehlblöcken; auch die vier isolierten Erfolgslogs enthalten diese Details nicht. ENVY-Reproduktionen belegen die beiden Fehlerklassen, nicht nachträglich die unbekannten konkreten Maczeitabläufe. Neue testinterne Stopp-/Recorderdiagnosen sichern den folgenden Macbefund. A1-Quellen, tatsächliches Binary, vollständige Logs und Exit101 erhalten.

Korrektur nur in Testfixtures: neun erfolgreiche Actor-Stoppaufrufe stellen nach ihrer letzten asynchronen Arbeit einen authentischen Stopp aus derselben StartedTake-/PreparedTake-/affinen Clockidentität aus. Ein noch zukünftiger geplanter Stopp bleibt; sonst gilt der aktuelle lokale Zeitpunkt ohne zusätzliches Zukunftsfenster. Der absichtlich rückdatierte Actor-Negativfall sendet weiterhin unverändert den alten Stopp und muss Partial mit Fehler bleiben. Die positive neue Regression prüft Saved, identische Take-/Teilnehmer-/Trackidentität, verlängertes korrektes Stoppfenster, leere Issues, vollständigen hashgeprüften Archive-Reopen sowie tatsächlichen Source-/SDK-/Worker-/Raumabschluss.

Die statische Fixture erwartet exakt die aus qualifizierter einmaliger Akquisitionszeit und tatsächlichem Stopp berechnete Anzahl ceil(duration/500000µs), unabhängig von der beobachteten Encoderlänge. Für jede Präsentation exakte Zeit und Dauer, lückenlose begrenzte Intervalle, unveränderte Pixel und exakter letzter Stopp. Die vorhandenen Assertions gegen SDK-Dauer-/Idle-Stopp stehen vor Ausgabe des authentischen Stopps; damit wird die Kausalität ohne Annahme einer weiteren180ms-Schedulerfrist geprüft. Ein vorhandenes synthetisches Codecgatter sichert allein die alte Prime-only-Assertion, ohne Clock-/SDK-Gates oder zusätzliche Bilder.720ms-Regressionsfall verlangt mindestens zwei tatsächliche korrekte Haltepräsentationen. Sämtliche bisherigen Assertion-Makrokörper der fünf geänderten Dateien erhalten; kein Timeout oder produktives Zeit-/Freshness-/Hold-/SDK-Verhalten geändert.

A2 hatte351 Erfolge/zwei Fehler/3 Ignorierte: strikte f64-Startgleichheit nach Completion-JSON-Rücklesen differierte um wenige letzte Binärstellen, auch im alten slow_room_delivery-Fall. Beide tatsächlichen Saved-Pfade hatten ihre vorherigen Zustandsprüfungen bestanden. A2-Quelle/Binary/Logs erhalten. A3 verwendet allein in den synthetischen Plans-Uhrbeobachtungen und Startkommandos eine ganze Millisekundengitterung; alle strikten alten Gleichheitsassertions und tatsächlichen präzisen Quellstempel bleiben. A3 bestand352 Fälle; nur die neue Regression öffnete das exklusiv vom Core gehaltene Archiv vor dessen tatsächlichem Shutdown und erhielt korrekt Busy. Sämtliche Saved-/Identitäts-/Start-/Stoppassertions davor bestanden. Quelle/Binary/Logs erhalten. A4 verlegt allein den neuen Hashinspektor in einen testinternen Callback nach echtem Core-Io-Ende und OS-Threadjoin; normale Sperren und alte Abschlussassertions unverändert. A4 bestand352 Fälle einschließlich aller vier ursprünglichen Macnamen und aller drei neuen Regressionen. Ein unveränderter expliziter Loch-Negativtest hatte seinen noch ungearbeiteten guten Frame vor injiziertem Fehler verworfen und meldete Failed statt Partial. Auch dieser Stand/Binary/Log erhalten. A5 wartet dort auf den tatsächlichen ersten kodierten Frame; die spätere Lochablehnung/Partial-/Präfixassertions bleiben exakt. Final A5: vollständiger portabler Screen-Satz353 verschiedene Erfolge/0 Fehler/3 bestehende explizite Windows-Web/native-Prozessfälle ignoriert. Alle vier ursprünglichen Macfehlernamen und die drei neuen Regressionen bestehen. Alle1183 bisherigen Rusttestnamen erhalten/1186 jetzt; drei absichtliche ursprüngliche/rückdatierte Negativpfade bleiben entsprechend geprüft. Fünf tatsächliche Cargo-Kommandos, final Exit0, insgesamt1409 erfolgreiche Ausführungen/353 unterschiedliche Fälle; erster Negativstand unverändert erhalten. Das ist noch kein neuer Mac-SDK-Pass.

976 eingefrorene Eingaben: fünf alte Testdateien geändert/eine neue Testdatei;970 alte/536 alte Rustdateien, sämtliche132 Core-Eingaben und alle produktiven SDK-/Worker-/Main-/iOS276-Build-/Appfix-/Manifest-/Lockpfade exakt. Normale Windows-/Android-/Core-/Server- und iOS-Scriptnachweise mit Herkunft aus276/275/274 übernommen, hier nicht erneut gebaut oder ausgeführt. Kleine Quelle genau einmal bei174/Referenz bei175, Basis ausschließlich vollständiger601-Stand b98fb7995dae17b9c06a355f9d5aae6866514850610e738ccf29559f95ef0e7d, danach602; alle596 übrigen Kinddateien und alten Dokpins exakt. Aktive Quellen niemals mutieren; nächste gesamte Maclast erst nach tatsächlichem ganzen175-Ende und frischer globaler Phasenfreigabe. Originale Macbefunde und alle negativen Kopien bleiben.

Gesamtauftrag Todo: tatsächlichen neuen602-Maclauf und danach iOS-Originalvideo/VideoToolbox/Orientierung weiterführen. Der gespeicherte finale601-iOS-SDK-/ABI-/Rust-/unsignierte Linkbefund wurde nach Herkunfts-/Integrationsreview vom Parent angenommen; TASK-0175 tatsächlich Done und archiviert. Das ist ausschließlich die enge Compiler-/Linkabnahme, keine Geräte-/Laufzeitabnahme. Normales iOS-main bleibt Metadaten-only; physische ENVY-/Pixel8-/Edge-/Thermiknachweise bleiben in Frage261 offen. Keine Gesamt-Review/Done/Archiv aus portablen Tests oder Quellenimport; die gesonderte175-Abnahme beruht auf den vier tatsächlichen Applekommandos und geprüfter Quellenintegration. Report:work/task155-screen-fixture-closure-verification.json.


### Private iOS-Originalspur und konkrete Mac-Fixturegrenzen (TASK-0155, Fortsetzung278)

Der separat bindbare iOS-Originalpfad verbindet die ausdrücklich gewählte Kamera mit dem vorhandenen geordneten Apple-Owner, qualifizierten rationalen Acquisition-Fakten, VideoToolbox und dem echten Original-/Dateiworker. iOS-Metadaten sind separat; Take-/Clock-Origin-/Formatbindung, Auswahl-/Inventar-/Raum-/Lifecycle-Widerrufe, gemeinsamer Live-/Originalplatz sowie Stop/Drain/OS-Join und Quarantäne bleiben verpflichtend. Normales iOS-main und Raumoriginalauswahl bleiben gated. Neuer dritter iOS-ABI-Vertrag bindet den bestehenden VideoToolbox/CoreMedia/CoreVideo-Vertrag; ein fehlgeschlagener Vertrag verhindert Cargo. Details:[Private iOS-Originalkamera](ios-original.md).

Tatsächlich auf ENVY:22 iOS-Kamerafälle, Screen354/3 bestehende Ausnahmen, Apple-Audio61, Mac-Kamera71, Encoder66 und Writer23/1 bestehende Ausnahme.597 unterschiedliche Rust-Erfolge/0 finale Fehler/vier explizite Ignorierte auf demselben erhaltenen Binary;1196 Inventarnamen/alle1186 bisherigen erhalten, zehn neue Fälle.13 Builder-/Privatquellenfälle bestanden. Normaler Windows-Client und device_probe gebaut/Exit0, nie gestartet. A1 reiner privater Callback-Sichtbarkeitsfehler vor Testbeginn und A2 drei neue Testinspektor-/Quarantäne-Erwartungsfehler samt Quelle/Binary/Logs erhalten. A3 final erfolgreich, A4 ergänzt ausschließlich diese Dokumentation; alle979 getesteten Code-/Header-/Scriptinputs bytegleich. Keine Sensor-/Hardware-/decodierbare-AVC-Abnahme aus dem strukturellen Codec.

Der vollständige tatsächliche602-Macbefund bleibt803/809 mit sechs Fehlern. Zwei Vorstartfixtures prüfen jetzt kausale Freigabe und tatsächlichen SDK-Aufruf-/Preflightzeitpunkt, statt eine noch zukünftige Deadline nach fremder Arbeit anzunehmen. Der Zwei-Spur-Fall liefert alle neun Kamerabilder und Screen-Präsentationen seines vollständigen300ms-Fensters, dessen authentischer Stop absichtlich350ms später zugestellt wird.393 alte Rust-Assertion-Makrokörper der elf geänderten Rustdateien erhalten. Drei damalige Audio-Ursachen bleiben unbekannt; dieselbe5s-/9600-Sample-Bedingung meldet jetzt Samplezahl, Source-State, Recycles und Ablauf. Der neue1.2s-Startblock-Negativfall hält die produktive Timestamp-Ablehnung und tatsächliche Sessionfreigabe aufrecht; keine Audio-Produktlockerung oder rückwirkende Macursache behauptet.

980 final eingefrorene Eingaben:13 alte Dateien geändert/vier neue,963 alte/531 alte Rustdateien und132 Core-Eingaben exakt; alle Manifeste/Lock/native Kamera-/Clock-/Freshnessregeln/private nix-Helper/Appfixes exakt. Die tatsächliche alte601-iOS-Prüfung bleibt eng angenommen, ersetzt den neuen606-Produktbefund nicht. Bestehendes175 wegen real geänderter iOS-Produktzweige entarchiviert/Todo; keine neue Aufgabe. Eine notwendige Quelle68632Bytes nur bei174, Referenz/601→602→606-Kette bei175. Neue separate606-Quelle/6772486Bytes/Digest7e57ef18baabbdefd04f100ce4930efd66e0e87a549bda0ed0d30f7d577ecf8b; getestete602/601/598/595 und Negative erhalten, kein Extraoverlay.174 besitzt ausdrücklich den nächsten GANZEN Macabschnitt;175 nur staging/read-only bis dessen tatsächlichem ganzen Ende/ausdrücklicher Freigabe und frischer globaler Phasenprüfung. Dann drei echte iOS-ABI-Verträge/Device-/Simulator-Rustchecks und unsignierte Links. Keine Last in Prozesslücken oder Mutation laufender Quellen.

Gesamtauftrag Todo: tatsächliche aktuelle Applebefunde übernehmen und unabhängig iOS-Raum-/Originalanbindung/Portrait-/Landscape-Darstellung weiterführen. Physische ENVY-/Pixel8-/Edge-/Thermiknachweise bleiben bei bestehender unbeantworteter Frage261. Kein Gesamt-Review/Done/Archiv; keine neuen Agenten/Tickets, App-/Simulator-/Sensorstarts, Installation/Signierung, Commits/PR/Push oder Bereinigung. Keine Root-/Buildanhänge. Nachweis:work/task155-ios-original-verification.json.
