# LocalTake – UI/UX-Überarbeitung Web und Slint (TASK-0218)

Stand 17.11.2026. Folgeauftrag aus TASK-0155 (Nutzerkommentar 927). Ziel: eine
Studiooberfläche, die nur die im aktuellen Zustand nötigen Bedienelemente zeigt,
seltene Aktionen in Menüs/Aufklappern bündelt, Web und native App angleicht und
die stockende native Bedienung behebt. Aufnahmequalität, Freigaben, Persistenz,
Transfer-/Exportbelege und Wiederaufnahme sind unverändert; geändert wurden nur
Darstellung, Anordnung und die UI-Aktualisierung.

## Vorher und nachher

| Bereich             | Vorher                                                                                                                                                                                                     | Nachher                                                                                                                                                                                                                                                                                                      |
| ------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Slint-Aufbau        | Eine einzige lange Scrollseite mit rund 20 Gruppen (Raum, Chat, Kameras, Bildschirme, Vorschau, Live, Audio, Maske, Geräte, Ablage, Prüfungen, Export) in fester Reihenfolge, auch während einer Aufnahme. | Drei Seiten wie im Web: **Studio**, **Einrichtung**, **Aufnahmen**. Kopfzeile mit Raumstatus, „Teilnehmer und Chat“ und „Menü“.                                                                                                                                                                              |
| Einstieg            | Name, Server, Raumname, Einladungslink und gespeicherte Räume zwischen allen anderen Gruppen.                                                                                                              | Studio ohne Raum: Karte „Raum öffnen“ (Einladung annehmen oder neuen Raum erstellen), Karte „Vor dem Raumöffnen“ mit Quellen-, Live- und Ablagestand und Sprung in die Einrichtung, gespeicherte Räume.                                                                                                      |
| Im Raum             | Kamerabilder und Bildschirme in getrennten Listen mit fester Höhe; Steuerung zwischen Text.                                                                                                                | Bühne ohne Scrollen: **Raster** oder **Fokus** auf eine gewählte Quelle (Antippen einer Kachel fokussiert), Streifen für die übrigen, **eigenes Bild** klein in der Ecke (allein im Raum groß), ausblendbar. Darunter Aufnahmestatus mit Bereitschaftsgründen, Live-Schalter, Aufnehmen/Stoppen und Trennen. |
| Teilnehmer und Chat | Eigene Gruppen in der Seitenmitte.                                                                                                                                                                         | Ab 1000 px rechte Spalte (ein-/ausblendbar), darunter als Vollbildüberlagerung.                                                                                                                                                                                                                              |
| Aufnahmesteuerung   | „Aufnahme vorbereiten“ und „Aufnahme stoppen“ nebeneinander, meist eines deaktiviert; Trennen, Neu verbinden und Qualität dazwischen.                                                                      | Ein Hauptknopf **Aufnehmen**/**Stoppen** nach gemeinsamem Take-Zustand wie im Web; **Trennen** bzw. **Neu verbinden** daneben. Qualität in Einrichtung · Aufnahme, erzwungenes Neu verbinden im Menü.                                                                                                        |
| Erklärungen         | Lange Absätze dauerhaft sichtbar.                                                                                                                                                                          | Kurzer Zustandstext sichtbar; Erläuterungen hinter „+ Hinweise: …“. Fehler, Warnungen, Teilbestände, laufende Vorgänge und Abbruchknöpfe bleiben immer sichtbar.                                                                                                                                             |
| Seltene Aktionen    | Alle Export-, Übernahme-, Reparatur- und Prüfaktionen gleichrangig.                                                                                                                                        | Aufnahmen: Bestand + Ziel, dann Aufnahmeexport, Webexport, Sitzungsexport. Audio-/Videoexport, Original-/Teilübernahme, Wiederherstellung und Web-Abgleich unter „+ Weitere Aktionen“. Menü: Raster/Fokus, eigenes Bild, Kamera-/Bildschirmbilder pausieren, eigene Vorschau, Neu verbinden, Über.           |
| Web-Bühne           | Alle Kameras gleich groß inklusive eigenem Bild; Bildschirme in eigenem Raster darunter.                                                                                                                   | Eine Bühne für Kameras und Bildschirme mit **Raster**/**Fokus**/**Eigenes Bild**; Klick oder Fokusknopf auf einer Kachel fokussiert; eigenes Bild klein in der Ecke. Kacheln heißen „Name · Kamera“ / „Name · Bildschirm“.                                                                                   |

Gemeinsame Begriffe: Studio, Einrichtung, Aufnahmen, Teilnehmer und Chat, Raster,
Fokus, Eigenes Bild, Aufnehmen/Stoppen, Live-Audio, Live-Kamera, Screen live,
Raumaudio, Originalablage, Teilbestand. Unterschiede in der Sache bleiben benannt:
Native Quellen und Live-Freigaben werden vor dem Raumöffnen gewählt; das Web
schaltet im Raum Mikrofon/Kamera stumm und pausiert Live gesammelt.

## Zweite Runde nach Nutzerfeedback (18.11.2026)

Rückmeldung: „noch weit weg von Riverside, es fehlen Icons, gute Positionierung,
Ausblenden von nicht immer Gebrauchtem“. Riverside wurde dafür erneut geprüft.
Lobby: große Vorschau mit Kamera-, Mikrofon- und Lautsprecherwahl daneben.
Studio: Vollbild-Bühne, Steuerleiste unten (Mikrofon, Kamera, Ton, Teilen,
Aufnehmen, Verlassen), Seitenpanels für Personen und Chat. Umgesetzt im
nativen Client:

- Durchgehend dunkles Studiodesign mit Lucide-Icons, denselben wie im Web
  (`apps/native/ui/icons`, erzeugt von `scripts/native-icons.mjs`, ISC-Lizenz
  beigelegt).
- **Lobby**: links Vorschaufläche mit Status-Chips (Quellen, Live, Bildschirm,
  Ablage; ein Klick öffnet die passende Einstellung) und Schnellwahl für
  Kamera/Mikrofon samt Live-Freigabe. Rechts „Studio betreten“ (Name,
  Einladungslink, Beitreten). „Neuen Raum erstellen“ ist eingeklappt;
  „Zuletzt verwendet“ erscheint nur mit gespeicherten Räumen.
- **Studio**: Bühne über die ganze Breite. Raster/Fokus/Eigenes Bild als
  Icon-Gruppe auf der Bühne. Zentrierte Steuerleiste mit runden Icon-Knöpfen
  (Mikrofon, Kamera, Ton, ggf. Bildschirm; pausiert rot wie bei Riverside),
  daneben roter Aufnahme-Knopf und Trennen. Kopfzeile nur mit Raumname,
  Statuspunkt und Icons (Einladen, Teilnehmer, Chat, Aufnahmen,
  Einstellungen, Menü); schmal wandern Einladen/Aufnahmen/Einstellungen ins
  Menü. Teilnehmer erscheinen als Zeilen mit Avatar und Verbindungspunkt.
- **Einstellungen** und **Aufnahmen** sind Überlagerungen mit
  Abschnittsnavigation (breit links mit Text, schmal als Icon-Leiste) und
  zeigen immer nur einen Abschnitt.
- Kachelhinweise erscheinen nur noch bei Besonderheiten (Schlüsselbild
  fehlt, Schwarzweiß, Fehler), nicht mehr bei normalem Empfang.

## Dritte Runde: Geräte sofort auffindbar (19.11.2026)

Rückmeldung: „Ich habe nicht auf Anhieb gefunden, wo ich Mikrofon und Kamera
einstelle.“ In B13 erschienen Geräte erst nach „Geräte suchen“ und mussten mit
„Hinzufügen“ übernommen werden; im Raum führte nur das Zahnrad dorthin.

- Unter Windows wird die Geräteliste beim Start automatisch gelesen. Das ist
  eine reine Auflistung; keine Kamera und kein Mikrofon werden geöffnet. Auf
  macOS/Android bleibt der ausdrückliche Zugriffs- bzw. Suchschritt.
- Lobby-Karte „Kamera, Mikrofon und Lautsprecher“ mit beschrifteten Zeilen
  (Icon, Name, Auswahlliste, „Verwenden“). Darunter steht, welche Quellen für
  die Aufnahme verwendet werden, jeweils mit X zum Entfernen. Die
  Live-Freigaben stehen direkt daneben; „Alle Geräteeinstellungen“ führt zur
  ausführlichen Seite.
- Im Studio steht „Geräte“ als runder Knopf direkt neben Mikrofon, Kamera und
  Ton. Kopfzeile breit mit Text: „Aufnahmen“, „Einstellungen“.
- Der Einstellungsabschnitt heißt jetzt „Kamera & Mikrofon“.

## Umsetzung des Design-Reviews TASK-0237 (22.11.2026)

Grundlage: `docs/design-review.md` (Fable 5.2 xhigh, Riverside frisch aus
offiziellen Quellen). Umgesetzt nach dessen Reihenfolge:

| Befund                   | Slint (B15)                                                                                                                               | Web                                                                                                       |
| ------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| M2 Geräte an den Knöpfen | Pfeil an Mikrofon/Kamera: Liste mit Häkchen, Wechsel über `replace-*` (wirkt ab nächster Aufnahme), während Aufnahme gesperrt mit Hinweis | Pfeil an Mikrofon/Kamera: Geräteliste mit Häkchen (`switchSource`), während Aufnahme gesperrt             |
| M4 keine toten Knöpfe    | „Mikrofon aus“/„Kamera aus“ anklickbar mit Erklärung und „Raum verlassen und Geräte wählen“; Beitritt ohne Geräte vorher benannt          | –                                                                                                         |
| M3/S1 Lobby              | Eine Karte: Eigener Raum / Mit Einladung, Name, Kamera, Mikrofon, Lautsprecher, Live-Schalter, Aufnahmeordner, Hauptknopf mit Grund       | **offen** (Ordnerdialog bleibt vorerst)                                                                   |
| M5 eine Steuerleiste     | Aufnehmen · Mikrofon ▾ · Kamera ▾ · Ton · Ansicht · Verlassen; rechte Leiste Teilnehmer/Chat/Aufnahmen/Einstellungen; ⋮-Menü entfällt     | Gleiches Muster mit Beschriftung; Ansicht und Live-Feinregler im Menü; „Verlassen“ rechts                 |
| M6 Statuszeile, Zeit     | Eine Zeile mit Kurzgrund, Details auf Klick; Kopfzeile „REC 12:34 · gesichert bis 12:31“                                                  | Eine Zeile über der Leiste mit Zeit und „gesichert bis“ bzw. Grund                                        |
| M7 Übertragung           | Nicht modale Karte mit Zustand je Teilnehmer                                                                                              | Nicht modale Karte; Dialog nur noch beim Verlassen während der Übertragung                                |
| M1 Gerüst, E3 dunkel     | –                                                                                                                                         | Standard dunkel; Seitenleiste im Raum zu, „Einstellungen“ beschriftet; Darstellung/Diagnose dorthin (S11) |
| S4, S5, S6, S7, S10, S12 | Kopierknopf, Initialen und Zustand, Fokus-Hinweis, „Ton aus“ rot, 44 px, Vorbereitung im Knopf                                            | „Bereit“ statt „Freigegeben“                                                                              |

Noch offen: Web-Lobby statt Ordnerdialog (M3/S1 Web), restliche Begriffe (M8,
u. a. „Einrichtung“, Hinweisbalken mit Pfaden S9), Einstellungen neu
geschnitten (S3), Sitzungskarten unter „Aufnahmen“ in Slint (S8), Kann-Punkte.

Nachtrag 22.11. abends (Auftrag über Koordination, B16):

- **Web-Lobby (M3/S1):** Ohne Raum zeigt das Web eine Karte statt des
  Ordnerdialogs: Name, Raumname bzw. Einladung, Aufnahmeordner, Kamera,
  Mikrofon, Aufnahmequalität, „Aufnahme freigeben“ mit Grund, Hauptknopf
  „Raum erstellen“/„Studio betreten“. Der Dialog bleibt nur für das erneute
  Freigeben eines gemerkten Ordners.
- **Lokal gesichert vs. beim Host (M8):** Web und Slint unterscheiden „Lokal
  gesichert – wird an … gesendet“ von „beim Host angekommen und geprüft“;
  Teilnehmerzustand „Vollständig beim Host“. Begriffe Aufnahmeordner,
  Kamera & Mikrofon, Verlassen, Einstellungen; Hinweis nach der Sitzung ohne
  Dateierklärungen (S9).
- **Slint Sitzungen (S8):** Karten je Sitzung mit Teilnehmern, Export je
  Sitzung oder Teilnehmer, Exportziel oben; Teilbestände bleiben benannt.
- **Web Safe Areas (S10):** `viewport-fit=cover`, Kopfzeile und Leiste mit
  `env(safe-area-inset-*)`.
- **Geprüft:** Web-Klickprüfung `work/task218-ui-check.mjs` (Lobby, Ordner,
  Geräte, Einwilligung, Raum per Knopf, Gerätemenü, Gast per Einladung,
  Aufnahme, Statuswechsel lokal → Host) und Browser-Smoke (Unterbrechung und
  Fortsetzung der Übertragung) bestanden; native Tests 134/0, UI-Smoke
  bestanden. B16: 53.845.504 Byte, SHA-256
  `1acaa32c437e1047f90c9f4b16cc1d8a04393569c2fbee626c10d2649690875d`, auf
  AMBOSS installiert und gestartet.
- **Befunde:** Die automatische Freigabe nach der Geräteprüfung ist seit dem
  23.11. entfernt (siehe unten). Ein Einladungslink wird bei bekanntem Namen
  weiter automatisch angenommen (Wiederaufnahme), ohne Freigabe.
  `tests/session.test.ts` schlägt in 3 Fällen
  unabhängig von dieser Arbeit fehl (Teststub ohne `observeClock`).
- **Noch offen:** S3 (Einstellungen neu geschnitten), Kann-Punkte K1–K7.

Prüfungen: Slint UI-Smoke im echten Fenster bestanden; native Tests 134
bestanden, 0 fehlgeschlagen; Web Typecheck, Vitest 23/23 und Browser-Smoke
(Edge 158, Host/Gast, Aufnahme, Gast-Neuladen während der Übertragung) bestanden.
Ansichtsbilder `work/task218-perf/v5/`, Web `work/studio-smoke.png`. Windows
B15: 53.367.296 Byte, SHA-256
`3fceead6e844ab31c037f50f5849d9707d0acbfb669e5b7d0ad76f6cd8125c88`, auf AMBOSS
installiert und gestartet (`work/task218-install/amboss-b15-start.png`).

## Vorschau und Pegel bei der Gerätewahl; Einwilligung nur per Klick (23.11.2026)

Auf Pauls Rückmeldung vom 22.11. („bei Auswahl der Geräte direkt eine Vorschau
und ein Audio-Meter“) und Ricks Präzisierung (Vorschau ist keine Einwilligung,
auch nicht bei Einladung mit bekanntem Namen):

- **Slint-Lobby:** Sobald Kamera oder Mikrofon gewählt sind, öffnet
  `lobby_preview.rs` beide lokal: Kamerabild mit etwa 15 Bildern/s im
  bestehenden 320×180-Vorschaukanal, Mikrofon als Pegelbalken (Spitze,
  −60…0 dBFS, sanfter Abfall) unter der Mikrofonwahl und in den Einstellungen.
  Hinweise: „Vorschau nur auf diesem Gerät“, „Sehr laut“, nach etwa 5 s unter
  −80 dBFS „Kein Signal. Ist das Mikrofon stumm oder das falsche gewählt?“. Es
  wird nichts geschrieben, gesendet oder vorgemerkt. Vor jedem Raumbeitritt
  (erstellen, beitreten, wieder öffnen) schließt die Lobby beide Geräte und
  wartet auf das Ende ihrer Threads; erst dann geht der Raumbefehl raus.
  Geräte- oder Seitenwechsel öffnet neu; geöffnet wird erst nach 0,75 s stabilem
  Lobbyzustand, damit ein gerade verlassener Raum seine Geräte freigeben kann.
  Windows und macOS; Android/iOS behalten ihren Ablauf.
- **Web-Lobby:** Vorschau gab es schon (nach Ordnerwahl). Der Pegel ist jetzt
  ein deutlicher Balken (dBFS-Skala, grün/rot, `role=meter`) mit denselben
  Hinweisen; die Lobby misst alle 50 ms und zeigt die Spitze je 150 ms.
- **Einwilligung:** Die Web-Laufzeit schaltet „Aufnahme freigeben“ nach der
  automatischen Geräteprüfung nicht mehr selbst ein. Die Freigabe bleibt eine
  persönliche Entscheidung: Sie übersteht technische Neuprüfungen (Qualität,
  Gerät, Ordner), gilt aber erst mit bestandener Prüfung als „Bereit“; aus nur
  per Schalter oder beim Verlassen. Vorher hob jede Neuprüfung die Freigabe auf
  und schaltete sie danach wieder ein – auch wenn sie bewusst aus war. Im Studio
  steht bei fehlender Freigabe „Deine Aufnahme ist nicht freigegeben.“ mit Knopf
  „Aufnahme freigeben“ (bisher sah ein Gast nur „Der Host startet die
  Aufnahme“). Die Testskripte schalten die Freigabe nun ausdrücklich ein.
- **Geprüft (nur synthetische Quellen):**
  - Native Tests `lobby_preview`: Bild und Pegel kommen an; Gerätewechsel
    öffnet jedes Gerät genau einmal neu; vor dem Raumbefehl sind beide
    Gerätethreads beendet und das Vorschaubild ist leer; Stille vs. leiser Raum
    (−50 dBFS ist Signal, digitale Stille nach 5 s „Kein Signal“).
  - Web-Klickprüfung `work/task218-ui-check.mjs`: Vorschau und Pegel in der
    Lobby, Pegel reagiert auf das Testsignal, stummes Mikrofon → „Kein Signal“,
    Mikrofonwechsel, bestandene Prüfung lässt die Freigabe aus, Freigabe per
    Klick, Raum, Gast, freigegebene Testaufnahme lokal gesichert und beim Host
    angekommen. Einladung mit gemerktem Namen: Beitritt automatisch, Freigabe
    aus, Host-Start blockiert („Gast Zwei: Geräte geprüft …“), keine Aufnahme
    und kein Transfer; erst nach dem Knopf im Studio darf der Host starten.
  - Browser-Smoke mit unterbrochener und fortgesetzter Übertragung bestanden.
  - Ansichtsbilder: `work/task218-perf/v7/v7-entry-check.png`,
    `v7-phone-entry-check-silent.png`, Web `work/task218-perf/web-ui-v7/`.
  - Native Gesamtlauf: 1635 bestanden, 4 fehlgeschlagen. Zwei iOS-Kameratests
    (`media_recorder::ios_camera_tests`) bestehen einzeln. Zwei
    iOS-Original-Roundtrips (`video_source::ios` automatic/portrait) laufen auch
    seriell in einen Timeout beim Schließen der synthetischen Quelle; der Code
    wurde in dieser Runde nicht berührt, iOS ist zurückgestellt.
- **Windows B17:** 54.096.384 Byte, SHA-256
  `03f60ec789fdeae3157773b0fae74e6b1f5b297e554bab65e903cf3369083634`
  (`work/task218-windows-b17/build.json`); auf ENVY mit Wegwerfprofil gestartet
  (Fenster sichtbar, sauber beendet). AMBOSS war am 23.11. um 02:20 UTC nicht
  erreichbar; die Installation folgt, sobald AMBOSS wieder erreichbar ist.

## Restliche Review-Punkte S3 und K1–K7 (23.11.2026)

Auf Pauls Frage „Worauf wartest du, wenn du noch Aufgaben aus dem Review offen
hast?“ umgesetzt:

| Punkt | Slint | Web |
|---|---|---|
| **S3 Einstellungen** | Fünf Abschnitte: Kamera & Mikrofon, Audio (Mikrofon live, „Mikrofon im Original stummschalten“, Ton der anderen), Video (Kamera live, eigenes Bild, „Kamera im Original schwärzen“), Bildschirm, Aufnahme (Qualität, Aufnahmeordner). „Live und Vorschau“, „Raumaudio“, „Speicher“ und „Originalmaske“ als eigene Abschnitte entfallen; Schalter statt Kontrollkästchen bzw. Doppelknöpfe. Im Raum öffnet „Einstellungen“ ein Seitenpanel mit dem, was jetzt änderbar ist (Qualität für den Host, Ton, eigenes Bild, Raster/Fokus, Füllen) und „Alle Einstellungen“; Gesperrtes steht in einem Satz. | Seitenleiste in denselben Abschnitten: Audio, Video, Bildschirm, Aufnahme (Qualität, Prüfung, „Aufnahme freigeben“), Aufnahmeordner mit „Erweitert: Dateien im Ordner“. |
| **K1 Ruhemodus** | offen | Steuerleiste blendet sich während der Aufnahme nach 4 s ohne Eingabe aus; Bewegung, Tippen, Taste oder Fokus holt sie zurück. Statuszeile mit REC, Zeit, „gesichert bis“ und Fehlern bleibt; bei ausgefallener Spur kein Ausblenden. |
| **K2 Eigenes Bild** | Klick setzt es in die nächste Ecke; ein-/ausblendbar. | Ebenso. |
| **K3 Tasten** | M Mikrofon, V Kamera, 1 Raster, 2 Fokus; in Beschreibungen und im Ansicht-Menü genannt. Eingabefelder behalten ihre Tasten. | Ebenso. |
| **K4 Gerätetest** | offen (Ausgabe öffnet nativ erst im Raum) | „Lautsprecher testen“ in der Lobby: kurzer Ton auf der Systemausgabe, öffnet keinen Eingang. Mikrofon: Pegel siehe oben. |
| **K5 Füllen/Einpassen** | „Kamerabilder füllen“ im Ansicht-Menü und Panel; nur Kameras, nur Ansicht. | Ebenso. |
| **K6 Wer wartet** | nicht umgesetzt | nicht umgesetzt |
| **K7 Chat** | Nachrichtenliste: Name klein, Text darunter, eigene Nachrichten als „Du“, scrollt mit. | bestand schon |

Geprüft: Slint-Probe mit neuen Ansichten (`work/task218-perf/v8/`, u. a.
`v8-settings-*.png`), native Testgruppen lobby_preview, room_controls_tests und
ios_audio::selection 31/31. Web: Typecheck, Klickprüfung und Browser-Smoke
erneut bestanden; `work/task218-k-check.mjs` prüft Lautsprechertest, Taste M,
Ruhemodus (Leiste weg, Statuszeile „00:04 · gesichert bis 00:02“ bleibt,
Bewegung holt sie zurück) und die Einstellungsabschnitte. Windows B18:
54.535.680 Byte, SHA-256
`ef9ca6b62bc09088c253e8f7df494cf2d90550c59ac92264f8408f8b158dc7c3`, auf ENVY
mit Wegwerfprofil gestartet. Am 23.11. um 07:47 UTC auf AMBOSS installiert
(`releases\2026-11-23-b18-review-rest`, Größe und SHA-256 geprüft,
Startmenü-Verknüpfung umgestellt, B11–B16 bleiben), über die Verknüpfung mit
Standardprofil gestartet; Fenster „LocalTake · Native“ sichtbar, nicht
minimiert, Aufnahme per PrintWindow (`start-check.png` auf AMBOSS). Es lief
vorher kein LocalTake.

K6 braucht eine neue Serverabfrage, die Raumteilnehmer vor dem Beitritt an
jeden mit Einladungslink herausgibt – eine Datenschutzentscheidung, daher nicht
ohne Pauls Zustimmung.

## Pauls Rückmeldung vom 23.11. (B19)

- **Erklärtexte entfernt:** u. a. „Aufgenommen wird lokal …“, „Vorschau nur auf
  diesem Gerät …“, „Sprich kurz: Der Balken …“, „Aus: Du wirst aufgenommen …“,
  Lautsprecherhinweis, „Ton der anderen ist aus …“, Erklärungen im
  Einstellungspanel und bei Live/eigenem Bild. Es bleiben Zustände, Fehler und
  Warnungen („Kein Signal – Mikrofon stumm oder falsch gewählt?“, „Sehr laut“,
  „Die Aufnahme enthält Stille/zeigt Schwarz“). Web ebenso.
- **Live folgt der Gerätewahl:** Die Schalter „Im Raum live zeigen“ (Lobby) und
  „Kamera/Mikrofon live“ (Einstellungen) entfallen. Eine gewählte Kamera bzw.
  ein gewähltes Mikrofon wird im Raum immer übertragen; im Raum bleiben
  Mikrofon- und Kameraknopf zum Stummschalten/Pausieren.
- **Kamera auf AMBOSS:** Neuer Lesetest `apps/native/examples/camera_formats_probe.rs`
  (öffnet die Quelle, liest nur Formate, kein Bild). Auf AMBOSS scheitert bereits
  Windows beim Erzeugen der Quelle für „AVerMedia HD Capture GC573 1“ (Treiber
  „AVerMedia Live Gamer 4K“, Status OK) mit 0xC00D36B4
  (MF_E_INVALIDMEDIATYPE) – vor jeder Formatwahl durch LocalTake. Das passt zu
  einer Capture-Karte ohne Eingangssignal oder mit einem Signal, das der
  Treiber nicht beschreiben kann (HDR, hohe Bildrate, Kopierschutz). Die Lobby
  zeigt diesen Fall jetzt in Worten statt nur als Code. Gegenprobe auf ENVY:
  integrierte Kamera mit 32 Formaten, darunter NV12 1280×720 30 Hz.
- **B19:** 54.089.728 Byte, SHA-256
  `96263e8b94cb2025af2a7c51488e167c0dbd023da017e596376a9d5f431f3cbd`, auf
  ENVY gestartet. Installation auf AMBOSS am 23.11. 08:59 UTC bewusst
  abgebrochen: das laufende B18 hatte offene Netzverbindungen (Raum
  möglicherweise aktiv); nichts verändert. Nach Pauls Freigabe (künftige Updates dürfen LocalTake auch mit offenem Raum beenden) um 09:48 UTC installiert (`releases\2026-11-23-b19-plain`, Größe und SHA-256 geprüft, Verknüpfung umgestellt, B11–B18 bleiben) und über die Startmenü-Verknüpfung gestartet; Fenster sichtbar, nicht minimiert. Zu diesem Zeitpunkt lief kein LocalTake mehr.

## Pauls Rückmeldung vom 23.11., 09:54 (B20)

- **Zurück:** Einstellungen und Aufnahmen haben oben in der Navigation „Zurück“
  bzw. im Raum „Zurück zum Studio“ (auch in der schmalen Ansicht).
- **Name:** Die Lobby füllt den Namen einmal mit dem Namen des zuletzt
  verwendeten Raums vor.
- **Zuletzt verwendet:** Die Räume stehen nach letzter Nutzung sortiert
  (Änderungszeit der Raumdatei im Profil) mit „Gerade eben“, „Vor 2 Stunden“,
  „Gestern“ …; darunter Name und Server. Der Raumname selbst wird lokal bisher
  nicht gespeichert.
- **GC573:** Die Karte ist nur als Aufnahmegerät (KSCATEGORY_VIDEO), nicht als
  Kamera registriert. Media Foundation kann sie in allen Varianten nicht
  öffnen (0xC00D36B4); Treiber 2.2802.64.107 vom 25.06.2026, Windows 11 25H2,
  Frame Server läuft, kein EnableFrameServerMode gesetzt. Programme, in denen
  sie funktioniert, nutzen DirectShow. Optionen: Frame Server für Media
  Foundation testweise abschalten (systemweit, umkehrbar) oder in LocalTake
  einen DirectShow-Weg für Capture-Karten ergänzen.
- **B20:** 54.136.832 Byte, SHA-256
  `c728596b9d428005c7f9b64a25334e30115354947a4dcf9aced65c9565e3e1bd`, am
  23.11. um 10:20 UTC auf AMBOSS installiert und gestartet (Fenster sichtbar).
## Ton im Raum (B21)

- **Leiser werdendes System:** Die Raumausgabe nutzte den Windows-Standard für
  Kommunikation (`eCommunications`). Windows behandelt das als Anruf und senkt
  standardmäßig alle anderen Klänge um 80 %. Jetzt wird wie bei normalen
  Programmen die Standardausgabe (`eConsole`) verwendet.
- **Ton an beim Betreten:** Auf Windows und macOS ist der Ton der anderen
  jetzt sofort an; Android/iOS behalten ihre Routenfreigabe.
- Geprüft: native Testgruppen playback, lobby_preview, room_controls_tests,
  ios_audio::selection, device_ui 122/122. B21: 54.137.856 Byte, SHA-256
  `4c0472c4ceb5fad22db0e6c988727b78238a83caf5f845a9ac1aebe0cc44014d`, am
  23.11. um 10:34 UTC auf AMBOSS installiert und gestartet.
## Capture-Karten über DirectShow (B22)

- **Ursache:** Die AVerMedia GC573 ist nur als Aufnahmegerät
  (KSCATEGORY_VIDEO) registriert; Media Foundation kann für sie keine Quelle
  anlegen (0xC00D36B4). Über DirectShow bietet sie NV12 u. a. 1920×1080 mit
  24–240 Bildern/s, 3840×2160 mit 24–60 und 1280×720 mit 50–60
  (`apps/native/examples/dshow_formats_probe.rs`).
- **Umsetzung:** `video_source/windows_dshow.rs`. Nur wenn Media Foundation das
  gewählte Gerät mit 0xC00D36B4 ablehnt, öffnet LocalTake dasselbe Gerät
  (gleicher Gerätepfad) über DirectShow. Gleicher Vertrag wie bisher: genau
  NV12 in der verlangten Größe, die verlangte Bildrate oder ein ganzzahliges
  Vielfaches davon, von dem jedes k-te Bild genommen wird (720p30 aus 720p60),
  keine Skalierung, kein anderes Pixelformat. Zeitstempel folgen dem Gerät,
  verankert beim ersten Bild; Farbraum BT.709 begrenzt (HDMI-Standard für HD).
  Ein volllaufender Puffer gilt als Fehler, nicht als stilles Verwerfen.
- **Geprüft auf AMBOSS** (`apps/native/examples/camera_live_probe.rs`,
  derselbe Weg wie Lobby und Raum; Bilder werden nur gezählt und verworfen):
  117 Bilder in 4 s, 1280×720, 29,99 Bilder/s, BT.709, sauber geschlossen.
- **B22:** 54.163.456 Byte, SHA-256`n  `6e48324834cb6df2b3ae81bef4c858be76cdd37273e329f8834f553610e8d10f`, am 23.11.
  um 11:05 UTC auf AMBOSS installiert und gestartet. Native Videotests 25/25.
  Eine Aufnahme mit der Karte (1080p30/4K30-Original) ist noch nicht geprüft.
## Eigene Vorschau schärfer und flüssiger (B23)

- Paul: „hat Lag und sieht sehr pixelig aus“. Ursache: Die eigene Vorschau war
  bewusst auf 320×180 und im Raum 5 Bilder/s begrenzt; als großes eigenes Bild
  auf einem großen Bildschirm wirkt das grob und ruckelig.
- Jetzt bis 1280×720 (Livegröße) mit 30 Bildern/s in Lobby und Raum; beim
  Verkleinern wird ein 2×2-Block gemittelt statt ein einzelnes Pixel genommen.
  Die Aufnahme selbst war davon nie betroffen (Originale in voller Qualität).
- Geprüft: Vorschau-/Lobby-/Videotests 58/58 (Größengrenzen und Abtastung
  angepasst). B23: 54.170.624 Byte, SHA-256
  `60eb3f63da0bc6afb3d94ffb69eb17ee3cf69ff0ee667604d134d6ecb1dcbece`, am
  23.11. um 11:22 UTC auf AMBOSS installiert und gestartet.
## Pauls Rückmeldung vom 23.11., 11:25 (B24)

- **Volle Auflösung:** Die eigene Vorschau geht jetzt bis 1920×1080. In der
  Lobby öffnet LocalTake die gewählte Kamera unter Windows zuerst in Full HD
  (1080p30, nur lokal, nie gesendet oder aufgenommen); kann sie das nicht
  direkt, nimmt die Lobby automatisch das 720p-Livebild.
- **„Neuer Raum“** sitzt jetzt bündig mit den gespeicherten Räumen (Symbol,
  Haken rechts).
- **Menüleiste entfernt;** „Über LocalTake“ steht in den Einstellungen.
- **Verlassen → Lobby:** Bisher blieb der Raum nach „Verlassen“ für ein
  Wiederverbinden gemerkt, und das Studio blieb mit „Neu verbinden“ stehen.
  Jetzt zeigt „Verlassen“ nach dem Trennen die Lobby; ein Verbindungsabbruch
  ohne „Verlassen“ behält weiter das Studio mit „Neu verbinden“.
- **Neuer Raum mit einem Feld:** Nur „Raumname“; der Server kommt aus dem
  zuletzt benutzten Raum und steht als „Server: …“ mit „Ändern“ darunter.
  (Dabei behoben: B20 hatte die Server-Vorbelegung mit der Anzeigezeile
  „Name · Host“ befüllt.)
- Geprüft: native Testgruppen 83/83. B24: 54.045.184 Byte, SHA-256
  `20de5bb6b08b9baf40edb04c9cdea2bfca20ec06abdf29caae6b795a760110c1`, am
  23.11. um 11:39 UTC auf AMBOSS installiert und gestartet.
## Pauls Rückmeldung vom 23.11., 12:02 (B25)

- **Treppiges Livebild:** Ursache ist der Software-Renderer von Slint; er
  ignoriert „smooth“ und vergrößert Bilder Pixel für Pixel. B25 baut zusätzlich
  den Skia-Renderer ein (Crates lagen für iOS schon im Lockfile; `Cargo.lock`
  unverändert). Slint wählt damit unter Windows Skia (GPU, glatte Skalierung)
  und fällt nur bei einem Fehler auf den Software-Renderer zurück. Der
  bisherige UI-Probe misst `take_snapshot()` und ist für GPU-Renderer nicht
  aussagekräftig (Software 6,6–9,7 ms, Skia 16–42 ms auf AMBOSS, inkl.
  GPU-Rücklesen); die echte Darstellung muss Paul beurteilen.
- **Fester Server:** Kein Servereingabefeld mehr. Neue Räume nutzen immer
  `https://record.lvl3.org` (beim Bauen über `LOCALTAKE_SERVER` änderbar);
  Einladungen bringen ihre Adresse selbst mit.
- **Einheitliche Knöpfe:** Alle Aktionsknöpfe sind gleich hoch (40 px) und
  gleich gestaltet; die Lobby-Fußzeile nutzt dieselben Knöpfe statt flacher
  Symbolknöpfe. Symbolknöpfe mit Beschriftung reservieren ihre volle Breite
  (vorher konnte der Text in den Nachbarknopf laufen).
- Geprüft: native Testgruppen 83/83; Lobby-Ansicht mit Skia gerendert
  (`work/task218-perf/v11/`). B25: 68.883.968 Byte, SHA-256
  `6c5a3293e141c8144377a1765ee88f1616e65aa7a698858f11fb6faf2024d575`, am
  23.11. um 12:36 UTC auf AMBOSS installiert und gestartet; Startbild zeigt
  Inhalt (kein Schwarzbild).

## Pauls Rückmeldung vom 23.11., 18:26 (B26)

- **Bild hakt und ist verzögert (B25):** Skia lud jedes 1080p-Vorschaubild
  neu auf die GPU und taktete die Darstellung anders. B26 nimmt Skia unter
  Windows wieder heraus (nur iOS behält es, wie vorher) und löst die Treppen
  anders: Die eigene Vorschau wird jetzt in der tatsächlich angezeigten
  Größe in physischen Pixeln berechnet (Lobby-Bild bzw. eigene Kachel im
  Raum, höchstens 1920×1080, nie größer als die Quelle). Beim Verkleinern
  mittelt sie alle Quellpixel der Zielfläche (Flächenfilter statt 2×2). Der
  Software-Renderer zeichnet das Bild damit 1:1, ohne Treppen und ohne
  Skalierung pro Bild; kleinere Ansichten kosten weniger Rechenzeit.
  Aufnahme, Originalqualität und Übertragung sind davon nicht betroffen.
- Geprüft: native Vorschau- und Lobbytests 55/55 einschließlich neuem Test
  (Zielgröße, Flächenmittel ohne Streifen, Begrenzung auf die Quellgröße);
  Start auf ENVY. B26: 53.986.304 Byte, SHA-256
  `d266e0bf0d480d023b6dc3f30145c2f5684ae0004ce78e7e05180412ab1a17fa`, am
  23.11. um 18:47 UTC auf AMBOSS unter `releases\2026-11-23-b26-smooth-preview`
  installiert und über den Startmenüeintrag sichtbar gestartet. B25 lief
  vorher nicht; nichts wurde beendet. `Cargo.lock` unverändert.

## Pauls Rückmeldung vom 24.11. (B27, Mac m6)

- **BRIO 4K ließ sich nicht öffnen:** Die Kamera listet 339 native Formate;
  NV12 1080p30/720p30 stehen an Index 325/295, gesucht wurde nur bis 256.
  Jetzt bis 4096. Außerdem meldet sie den Start mit einem leeren Stream-Tick,
  der als Zeitfehler galt; ein Tick vor dem ersten Bild wird jetzt übergangen,
  spätere Lücken bleiben Fehler. Diagnose auf AMBOSS nur mit Formatliste und
  Pufferlängen (`camera_formats_probe`, `camera_sample_probe`), ohne Bilddaten.
- **Pixelig im Raum:** Die Raumkamera läuft in 1280×720; die eigene Vorschau
  wird jetzt bilinear auf die angezeigte Größe vergrößert (nur die eigene
  Vorschau; Livebild, Aufnahme und Fernbilder unverändert).
- **Zuletzt verwendet:** Der Raumname wird beim Betreten in
  `room-titles/<key>.txt` im Profil gemerkt (Raumdateien unverändert) und als
  Titel gezeigt, darunter Zeit und eigener Name.
- **Nach dem Verlassen:** Raumname, Einladung und Modus werden beim Betreten
  geleert; der zuletzt genutzte Raum ist danach vorausgewählt.
- **Knöpfe unter „Raum öffnen“:** teilen sich die Breite und kürzen notfalls
  den Text („Geräte“, „Bildschirm“, „Einstellungen“), statt über die Karte
  hinauszulaufen.
- **macOS-Fehlerleiste:** Der Hinweis nach einer Systemunterbrechung erscheint
  nur noch, wenn tatsächlich ein Raum offen war (`room_closed`), ist kürzer
  und lässt sich schließen. Die Bestätigung beim nächsten Öffnen bleibt.
- **macOS-Zugriffsfrage:** Die Prüfung akzeptierte nur die Kennung
  `dev.localtake.native`; die installierte Vorschau-App heißt
  `dev.localtake.native.task155448preview`. Entwicklervarianten mit diesem
  Präfix sind jetzt erlaubt. „Zugriff erlauben“ in der Lobby fragt das System
  direkt (erst Kamera, dann Mikrofon). Gerätekarte ohne Hinweisblöcke; Status
  nur, solange der Zugriff fehlt.
- Geprüft: native Tests 103/103 (Vorschau, Kamera, Raumsteuerung, macOS-Zugriff,
  Lobby), Kern-Tests Lebenszyklus/Sitzung 11/11. B27: 54.085.632 Byte, SHA-256
  `994d4cf65f71b389c59d9cb4c09ffac4d7c74ff05238cde75701b07c8526c5f6`, am 24.11.
  um 10:33 UTC auf AMBOSS installiert und gestartet. B27 enthält noch die erste
  Variante des Lebenszyklus-Hinweises (unter Windows ohne praktische Wirkung);
  der nächste Windows-Stand übernimmt die korrigierte.
- **Mac m6** (24.11., 10:51 UTC auf PRIDE): Zugriffsprüfung, Fehlerleiste und
  Gerätekarte wie oben.

## Pauls Rückmeldung vom 24.11., 11:03 (Mac m7)

- **Kamera auf dem Mac ohne Bild:** Mac-Kamera- und Mikrofonwahl bleiben bis
  zum Raum ungebunden; ihre Live-Quelle lieferte vorher absichtlich „nicht
  verfügbar“, die Lobby-Vorschau blieb deshalb leer. Neu ist ein lokaler
  Vorschauweg (`preview_live`, `Admission::for_preview`): gilt nur solange die
  Wahl gilt, verbraucht die Raumbindung nicht und nimmt die Wahl bei einem
  Fehler nicht zurück. Wird weder gesendet noch aufgenommen.
- **Zugriff mit einem Klick:** „Zugriff erlauben“ fragt Kamera, Mikrofon und
  Bildschirmaufnahme nacheinander; jede Frage folgt, wenn die vorige
  beantwortet ist.
- **Bildschirmaufnahme vorab:** macOS-Freigabe über
  `CGRequestScreenCaptureAccess`; macOS fragt nur einmal, danach öffnet der
  Knopf die passende Systemeinstellung. Der Status wird alle 2 s gelesen.
- Geprüft: native Tests 168/168 (Mac-Kamera, Mac-Mikrofon, Quellenwahl,
  Lobby, Vorschau), macOS-Bau ohne Fehler. m7 am 24.11. um 11:18 UTC auf PRIDE
  installiert und gestartet (m6 regulär beendet). Kamerabild und Systemfragen
  am Mac selbst sind nicht von mir geprüft (Klick und Kamera nur durch Paul).

## Pauls Rückmeldung vom 24.11., 11:24 (B28, Mac m8)

- **Standardgeräte:** In der Lobby werden Kamera und Mikrofon automatisch auf
  das Systemstandardgerät (sonst das erste der Liste) gesetzt, sobald die
  Liste da ist, nichts gewählt ist und der Zugriff erlaubt ist; die Liste wird
  dafür einmal selbst gelesen. Einmal je Geräteliste; „Keine Kamera“ bleibt
  eine bewusste Wahl.
- **Mac-Kamera „Keine Kamera für diese Sitzung freigegeben“:** Die
  Mac-Livequelle wartete nur 2 s auf den Kamerastart und endete danach ohne
  Fehler, was die Lobby als „nicht freigegeben“ zeigte. Jetzt 10 s und ein
  echter Zeitfehler. Die Lobby meldet den ersten, eigentlichen Fehler statt
  den des Ersatzwegs; auf dem Mac wird der vor dem Raum unbrauchbare Ersatzweg
  nicht mehr versucht. Ursache nicht am Gerät bestätigt (PRIDE nicht
  erreichbar).
- Geprüft: native Tests 196/196 (Lobby, Vorschau, Mac-Kamera, Mac-Mikrofon,
  Quellenwahl, Raumsteuerung, Geräte). B28: 54.104.064 Byte, SHA-256
  `c600f15bd932327a954f11eec86d18d9155a947dbcf89d19757330a59eba3489`,
  am 24.11. um 15:25 UTC auf AMBOSS installiert und gestartet.

## BRIO schwarzweiß (B29)

- Die BRIO meldet Matrix (BT.601) und Bereich (voll), aber keine Primärfarben
  und keine Übertragungskurve. Die Farbregel verlangte beides ausdrücklich und
  zeigte sonst bewusst nur Luma. Jetzt gilt: Matrix und Bereich müssen
  angegeben sein; fehlen Primärfarben/Kurve oder sind sie „unbekannt“, wird
  der SDR-Webcam-Standard BT.709 angenommen. Ausdrücklich andere Werte
  (BT.2020, HDR, …) bleiben nicht unterstützt (Schwarzweißhinweis).
- Anzeige-Tests Android/macOS an das seit B23 gültige Full-HD-Budget
  angepasst (720p bleibt 720p statt 320×180).
- Geprüft: Kamera-/Vorschau-/Anzeigetests 53/53 (Windows-Kamera, Anzeige);
  die zwei bekannten iOS-Original-Roundtrips laufen weiter in Timeouts
  (vorbestehend). B29: 54.103.552 Byte, SHA-256
  `d57c2b21ace3dcc0f1df2716a2b076bd5d52f0c66e019359f9fb623238354e03`, am
  24.11. um 16:27 UTC auf AMBOSS installiert und gestartet. Mac m8 wartet auf
  PRIDE im Heimnetz.

## Abend 24.11. (B30–B32, Mac m9–m11)

- **Ruckeln (B30):** BRIO liefert gemessen 30,2/29,9 Bilder/s mit bis zu
  15 ms Zeitstempel-Zittern; der 33-ms-Mindestabstand der Vorschau warf
  dadurch Bilder weg. Jetzt 16 ms.
- **Gerätekarte (B31/m10):** eine Zeile je gewählter Quelle (Gerätemenü mit
  richtiger Auswahl, × zum Entfernen), „Kamera/Mikrofon hinzufügen …“,
  „Geräte neu suchen“. Entfernt: „Quelle sperren“, „Alle Quellen sperren“,
  Geräteliste.
- **Lokale Bildschirmvorschau (B31):** statt 480×270 bei 5 Bildern/s jetzt
  bis 1920×1080, flächengemittelt, 10 Bilder/s. Live-Profil (640×360,
  15 Bilder/s, 750 kbit/s) unverändert, Anhebung offen.
- **Bildschirm-Dialog (B32, Windows):** „Bildschirm teilen“ / „Anderes
  Fenster/Bildschirm“ und „Teilen beenden“; nach der ausdrücklichen Auswahl
  folgen Aufnahme- und Livefreigabe automatisch.
- **Kopfzeile:** Knöpfe senkrecht zentriert, 12 px Rand rechts.
- **Mac-Kamera:** Livepfad verwirft einzelne Bilder mit unbrauchbarer Zeit
  (Fehler erst nach 60 in Folge, mit Grund); die strengen Uhrprüfungen im
  Kamerapfad melden jetzt ihren genauen Grund in der Lobby (Diagnose,
  Entscheidungen unverändert). Ursache am Gerät noch nicht bestätigt.
- **Mac-Zugriff:** Bildschirmaufnahme hält den Hinweis nach der ersten Frage
  nicht mehr auf (macOS meldet neue Freigaben erst nach Neustart). Ad-hoc
  signierte Testbauten gelten für macOS je Bau als neue App.
- Geprüft: native Tests 429/429 (Mac-Kamera/-Uhr, Bildschirm, Lobby) bzw.
  270/271 vor der Testanpassung; B32 SHA-256 `64a482fa…b133` (19:18 UTC
  AMBOSS), m11 (19:21 UTC PRIDE).
- **Offen:** mehrere Kameras im Raum sehen/stummschalten, Bildschirmteilen im
  Raum an/aus und wechseln, Live-Profil anheben.

## MacBook-Kamera und Bildschirm in Full HD (B33, Mac m12)

- **MacBook-Kamera:** Systemprotokoll auf PRIDE zeigte: Sitzung startet
  (1280×720 `420v`, 30 Bilder/s) und wird 0,5 s später von LocalTake beendet;
  Lobby meldete „Gerätezeit oder Bildfolge …“ ohne Grund. Ursache:
  `Time::valid` verlangte `flags == 1`; die Kamera liefert gerundete
  Zeitstempel (`kCMTimeFlags_HasBeenRounded`, flags 3). Jetzt gültig, wenn das
  Gültig-Bit gesetzt ist; gerundete Zeiten werden um einen Takt ihrer Skala
  verbreitert (ehrliche Schranken). Unendlich/unbestimmt bleiben ungültig.
  Nach m12 läuft die Kamerasitzung auf PRIDE ohne Abbruch (Protokoll), Bild
  von Paul zu bestätigen.
- **Bildschirm live (Windows, Android):** eigenes Profil bis 1920×1080,
  15 Bilder/s, 2,5 Mbit/s, Verkleinerung flächengemittelt; Kamera-Live
  unverändert (640×360). Original-Bildschirmaufnahme weiterhin bis 3840×2160.
- Geprüft: Mac-Kamera/-Uhr/Bildschirm 473/473, Live/Bildschirm 836/836.
  B33 SHA-256 `21428c24…8694` (19:59 UTC AMBOSS), m12 (19:52 UTC PRIDE).

## Bildschirm teilen im Raum (B34, 25.11.)

- **Vorher:** Quellen standen beim Beitreten fest. Wer ohne Bildschirm beitrat,
  konnte im Raum nicht teilen; Wechseln oder Beenden ging nur über Verlassen.
  Der Recorder verwarf jede Änderung der Spurbelegung.
- **Jetzt (Windows):** Knopf „Teilen“ in der Raumleiste. Ein Klick öffnet die
  Windows-Auswahl; die gewählte Quelle wird für Live und die nächste Aufnahme
  freigegeben (wie in der Lobby). Menü: „Livebild pausieren/fortsetzen“
  (jederzeit, auch während der Aufnahme), „Anderes Fenster oder
  Bildschirm …“ und „Teilen beenden“ (zwischen Aufnahmen).
- **Während einer Aufnahme** bleibt die gewählte Bildschirmquelle bis zum Stopp
  im Original; Wechseln/Beenden ist erst danach möglich. Die Oberfläche sagt
  das ausdrücklich (kein verdecktes Weiteraufnehmen).
- Technik: `Choices::screen_in_room` erlaubt in einem offenen Raum nur
  Bildschirmänderungen, veröffentlicht sie über den bestehenden
  Quellenkanal; der Recorder pinnt bei jeder Vorbereitung die vollständige
  Belegung (Windows darf sie zwischen Aufnahmen ändern, leer bleibt ungültig).
  Mac/Android/iOS unverändert. Kamera/Mikrofon hinzufügen oder entfernen
  bleibt im Raum gesperrt.
- Geprüft: Build ohne neue Warnungen; native Tests zu Quellen/Recorder/Screen
  86/86 inkl. neuem Test; Gesamtlauf 1632/10 – 8 macOS-Bildschirm-Fristtests
  bestehen einzeln, 2–3 iOS-Original-Roundtrips sind der bekannte Timeout aus
  B17. Raumablauf mit echter Windows-Auswahl nicht automatisiert geprüft
  (Systemdialog); B34 SHA-256 `6d2e863f…b2e4` auf AMBOSS installiert und über
  das Startmenü sichtbar gestartet (10:00 UTC), B33 dafür beendet.

## Live oder nur Aufnahme, eigenes geteiltes Bild (B35, 25.11.)

Pauls Rückmeldung 10:45: geteiltes Bild selbst sehen; wählbar, was live geht
und was nur aufgenommen wird; bereits gewählte Geräte nicht erneut anbieten.

- **Eigenes geteiltes Bild (Windows):** Die Kachel „Dein Bildschirm“ zeigt
  jetzt auch im Raum das tatsächlich geteilte Livebild (vorher nur die lokale
  Vorab-Vorschau). Der Encoder-Thread kopiert höchstens zehn Bilder/s; die
  Verkleinerung auf ≤960×540 und Farbumrechnung (BT.709 begrenzt → RGB)
  passiert im UI-Takt. Pausiert/beendet: Kachel verschwindet nach 2 s.
- **Live oder nur Aufnahme:** Jede Kamera- und Mikrofonzeile hat einen Schalter
  „Live“/„Nur Aufnahme“. Pro Art ist genau eine Quelle live (das
  Live-Protokoll hat je einen Kamera-, Mikrofon- und Bildschirmkanal); die
  übrigen werden nur aufgenommen. Standard bleibt die erste. Im Raum gibt es
  dafür „Live senden“ im Kamera- bzw. Mikrofonmenü (ab zwei Quellen), wirksam
  sofort zwischen Aufnahmen; eine laufende Aufnahme behält ihre Wahl. Ein
  Gerätewechsel behält die Live-Rolle; Entfernen fällt auf die erste zurück.
- **Hinzufügen:** „Kamera/Mikrofon hinzufügen …“ listet nur noch nicht gewählte
  Geräte und verschwindet, wenn alle gewählt sind.
- Technik: `Choices::live_id/choose_live_source/live_rows`; nur die gewählte
  Quelle trägt ihre Live-Factory; `IdleVideo/IdleAudio` und die Aufnahme
  (`attach`) nehmen die gewählte, sonst die erste. Spurbelegung unverändert.
- Geprüft: neue Tests (Live-Wahl inkl. Raumveröffentlichung, eigene
  Bildschirmansicht: Größe/Drosselung/Grau/Rot), angepasste Idle-Tests;
  betroffene Module 145/145; Gesamtlauf 1641/3 (nur die bekannten
  iOS-Timeouts). B35 auf ENVY mit Wegwerfprofil gestartet: Lobby und
  Gerätekarte mit „Live“-Schaltern sichtbar, Hinzufügen-Felder bei nur einer
  Kamera/einem Mikrofon korrekt ausgeblendet
  (`work/task218-b35-smoke/devices.png`). B35 SHA-256 `a78da50f…c26a`.
- **Noch offen:** Vorschau aller eigenen Quellen untereinander mit Tags
  (zusätzliche Kameras müssen dafür zwischen Aufnahmen geöffnet werden) und
  adaptive Livequalität bis zur Quellqualität.

## Fehler: Bildschirm live seit B33 ohne Bild (B36, 25.11.)

- **Ursache (eigener Fehler aus B33):** Das Livebild-Profil für Bildschirme
  verlangte bis 1920×1080, der echte Windows-Live-Encoder
  (`new_screen_live_srgb`) nimmt aber höchstens 640×360 an. Die Encodererzeugung
  schlug fehl, das Bildschirm-Livebild blieb aus; auch die eigene Ansicht aus
  B35 hätte kein Bild bekommen. Die Tests liefen mit dem synthetischen Codec,
  der 1080p zuließ.
- **Zusätzlich gemessen** (`examples/live_level_probe.rs`, echter MF-Encoder,
  nur synthetisch): Der Encoder wählt die H.264-Stufe nach Auflösung (360p 2.2,
  720p 3.1, 1080p 4.0). Kern-Sendeprüfung und alle nativen Empfänger erlauben
  höchstens Stufe 3.1 und 1280×720. 1080p und mehr braucht eine abgestimmte
  Änderung an Encoder, Kern, Empfängern und Decodern (Teil der adaptiven
  Livequalität).
- **Behebung:** Bildschirm live 1280×720 (Stufe 3.1), doppelt so scharf wie vor
  B33 und mit allen Gegenstellen verträglich. Der synthetische Codec erzwingt
  jetzt dieselbe Grenze, und ein neuer Windows-Test schickt den echten Encoder
  (Kamera und Bildschirm, 4K-Quelle) durch die echte Raumprüfung, ein Fehler
  dieser Art fällt damit sofort auf.
- Geprüft: Probe Bildschirm 1280×720 → Stufe 3.1; Bildschirm-/Recorder-Tests
  865/865; Gesamtlauf 1643/2 (bekannte iOS-Timeouts). B36 SHA-256
  `82d90bb4…5b98` (enthält B35). AMBOSS war 11:28–13:20 UTC nicht erreichbar,
  Installation steht aus.
- **Adaptive Livequalität, Befund:** Die eingebundene WebRTC-Bibliothek
  (`rtc` 0.21.1) enthält Google Congestion Control (`interceptor::Gcc`, Verzögerungs-
  und Verlustregler) samt TWCC, Pacer und Zielrate in den Senderstatistiken
  (`configure_congestion_control`). Geplant: einschalten, pro Gegenstelle die
  Zielrate lesen, Minimum über alle Gegenstellen auf Kamera/Bildschirm
  aufteilen, Encoder-Bitrate laufend anpassen und Auflösungsstufen bis zur
  Quelle (nach Anhebung der Stufen-/Größengrenzen).
## Adaptive Livequalität (B37, 25.11.)

Pauls Wunsch 10:46: Livebild immer auf stabile Übertragung optimiert,
automatisch herunter bei schlechter und hoch bei besserer Verbindung, mit
dokumentiertem Verfahren, bis zur Quellqualität.

> **Korrigiert in B39:** Der hier beschriebene TWCC-/GCC-Weg brach das
> Livebild zu Browsern nach etwa einer Sekunde ab (Browser-Interop-Probe). B39
> regelt verlustbasiert über RTCP-Empfängerberichte, siehe unten.

- **Verfahren:** Google Congestion Control (draft-ietf-rmcat-gcc;
  Verzögerungsregler mit Kalman-/Overuse-Erkennung und Verlustregler,
  kombiniert über das Minimum), wie es die eingebundene Bibliothek `rtc`
  0.21.1 mitbringt, mit TWCC-Rückmeldung der Gegenstelle (Browser liefern sie
  standardmäßig). `rtc.rs`: `configure_congestion_control` (Start 1,5 Mbit/s,
  150 kbit/s bis 20 Mbit/s je Verbindung). Der Bibliotheks-Pacer gibt genau
  mit der Schätzung frei; ein Burstbudget von 2 Mbit lässt Schlüsselbilder
  sofort durch (sonst bis zu 0,4 s Zusatzverzögerung je Schlüsselbild), der
  Mittelwert bleibt gepaced.
- **Weg zur Kamera/zum Bildschirm:** Jede Sende-Task liest zweimal pro Sekunde
  die Zielrate ihrer Verbindung aus den Senderstatistiken und meldet sie an den
  Feed (`Video::report_target`). Der Encoder richtet sich nach dem Minimum über
  alle Gegenstellen (ein kodiertes Bild bedient alle), Einträge älter als 5 s
  zählen nicht.
- **Aufteilung:** zuerst 80 kbit/s Audio, dann 85 % (Encoder-/Paket-Reserve);
  laufen Kamera und Bildschirm, bekommt der Bildschirm 65 %, die Kamera 35 %.
  Grenzen: Kamera 150 kbit/s–1,2 Mbit/s (360p) bzw. 0,6–2,5 Mbit/s (720p),
  Bildschirm 0,3–4 Mbit/s. Ohne Gegenstelle gilt die bisherige Profilrate.
- **Encoder:** Windows ändert die Rate im laufenden Betrieb
  (`CODECAPI_AVEncCommonMeanBitRate`), geprüft einmal pro Sekunde, Änderungen
  unter 8 % werden ignoriert. Am echten Encoder gemessen (Rauschen, 15 Bilder/s,
  je 6 s): 200 kbit/s → 103 %, 1,5 Mbit/s → 84 %, nach Wechseln mit
  Einschwingen. macOS/Android behalten vorerst ihre feste Rate.
- **Auflösungsstufe Kamera:** 640×360 ↔ 1280×720 (Quelle größer als 360p):
  hoch nach 5 s mit ≥1,5 Mbit/s Kameraanteil, sofort herunter unter 1 Mbit/s.
  Ein Stufenwechsel erzeugt einen neuen Encoder mit neuer SPS und
  Schlüsselbild. 1280×720 ist die heutige Grenze aller Empfänger (Stufe 3.1);
  darüber (1080p/4K) braucht Kern-, Empfänger- und Decoderänderungen.
- Geprüft: Kern 381/381, darunter der echte Loopback-Transporttest mit neuer
  Bedingung „GCC-Schätzung kommt am Feed an“ (beide SDP-Rollen, ≈1,6 Mbit/s nach
  ≈2 s). Neue App-Tests: Aufteilung/Grenzen, laufender Encoder folgt einer
  gemeldeten Schätzung, Kamera-Stufe hoch/runter, echter Encoder nimmt 360p/720p
  und Ratenwechsel an. Gesamtlauf 1646/2 (bekannte iOS-Timeouts).
  **Nicht geprüft:** Gegenstelle Browser (TWCC ist dort Standard, aber hier
  ohne Lauf) und echtes Netz mit Engpass. B37 SHA-256 `a1983d49…0baa` (enthält
  B36).
## Eigenständige Windows-exe, kein Terminal, Räume aus der Liste (B38, m13, 25.11.)

Pauls Rückmeldung 15:12: wirklich eigenständige exe, ohne sichtbares
Terminal starten, auch auf OSX starten, vergangene Räume aus der Liste nehmen.

- **Terminal:** `main.rs` setzt das Windows-GUI-Subsystem nur ohne
  `debug_assertions`. Alle bisherigen Kandidaten waren optimierte
  Entwicklungsbuilds, daher das Konsolenfenster. Ab B38 Release-Build.
- **Eigenständige exe:** `scripts/native-build.ps1 -Action Release`: C-Laufzeit
  statisch (`+crt-static`, entfernt die einzige Fremdabhängigkeit
  `VCRUNTIME140.dll`; alles Übrige gehört zu Windows 10/11), Release-Profil mit
  LTO und Strip, eigenes Zielverzeichnis. Abweichend vom Workspace-Standard
  bleibt `panic = unwind` (Worker-Wächter beenden Live/Original sauber statt
  die Aufnahme abzubrechen) und `opt-level = 3` (Vorschau/Bildschirmumrechnung
  wie in den geprüften Kandidaten). Die `debug_assertions`-Pfade außerhalb
  Androids sind nur Diagnose.
- **Räume aus der Liste:** × je Eintrag unter „Zuletzt verwendet“. Es wird nur
  ein Merker `profile/room-hidden/<key>.hidden` geschrieben; die gespeicherte
  Raumidentität, Übertragungen und Wiederaufnahme bleiben unberührt (Löschen
  hätte offene Übertragungen dieses Raums unerreichbar machen können). Wird
  der Raum wieder betreten (z. B. per neuer Einladung), erscheint er wieder.
  Test: Merker/Cache/Rückkehr, ungültige Schlüssel werden kein Dateiname.
- **macOS m13:** m12 plus alle 27 seit m12 geänderten Dateien (B34–B38),
  Build auf PRIDE wie bisher.
## Livebild bis zur Quelle, eigene Quellen, Mac-Gleichstand (B39, m14, 25.11.)

Offene Liste nach B38 (Pauls Auftrag 15:01: bis zum Ziel weiterarbeiten,
dann ein Rollout): gestapelte eigene Quellen mit Markierungen, Livebild über
720p bis zur Quellqualität, Mac-Gleichstand, Web-Abgleich, Browser-Gast.

- **Fehler in B37 gefunden und behoben:** Mit eingeschaltetem TWCC-Sender
  (Transport-wide-CC-Header plus Rückmeldung) blieb das native Livebild bei
  Browser-Gegenstellen nach ≈1 s stehen. Die Browser-Interop-Probe
  (`scripts/native-rtc-smoke.mjs`) isolierte das: nur TWCC → Abbruch, nur
  Verlustregelung → stabil. Der Pacer war nicht die Ursache.
- **Verfahren jetzt:** verlustbasierter Regler aus Google Congestion Control
  (draft-ietf-rmcat-gcc §5.5, `rtc::interceptor::LossController`): unter 2 %
  Verlust +5 % je Bericht, über 10 % Rücknahme proportional zum Verlust.
  Eingang ist `fraction_lost` aus den RTCP-Empfängerberichten, die jede
  Gegenstelle (Browser wie nativ) ohnehin sendet; `rtcp_timing` reicht sie
  durch. Start 3 Mbit/s je Verbindung, Bereich 150 kbit/s–20 Mbit/s. Weiter
  wie in B37: Minimum über alle Gegenstellen, Audio-Reserve, 85 %,
  Bildschirm 65 % / Kamera 35 %.
- **Größenstufen bis zur Quelle:** Kamera 640×360 → 1280×720 → 1920×1080,
  Bildschirm 1280×720 → 1920×1080 → 2560×1440 → 3840×2160, jeweils nur bis
  zur Quellgröße (Seitenverhältnis bleibt). Jede Stufe hat ein Ratenband;
  hoch nach 5 s stabilem Anteil über der Schwelle, sofort zur höchsten
  passenden Stufe herunter. Stufenwechsel = neuer Encoder mit SPS und
  Schlüsselbild, Ratenänderungen innerhalb einer Stufe laufen ohne Neustart.
  Windows (`CODECAPI_AVEncCommonMeanBitRate`) und neu macOS
  (`kVTCompressionPropertyKey_AverageBitRate`) passen die Rate live an.
- **Empfang bis 4K:** Kern (`live`, `h264_receive`, `incoming_video`),
  Decoder Windows/macOS/Android und Puffergrenzen akzeptieren H.264 bis Stufe
  5.1 und 3840×2160 (Einheit bis 2 MiB, Decoderpuffer bis 16 MiB). Die
  Anzeige bleibt verkleinert; die Aufnahme ist davon unberührt.
- **Bildschirm-Farbumrechnung** (BT.709 → sRGB-Übertragung) für 4K: seriell
  74 ms je Bild (mehr als ein Kern bei 15 Bildern/s), jetzt in bis zu vier
  Zeilenbändern parallel; Ergebnis byte-gleich zur seriellen Umrechnung
  (Test mit 2/3/4/7 Bändern).
- **Eigene Quellen gestapelt:** Menüpunkt „Alle eigenen Quellen“ öffnet rechts
  „Deine Quellen“: jede gewählte Quelle untereinander, scrollend, mit
  Vorschau (Live-Kamera, weitere Kameras als gedrosselte Seitenvorschau,
  geteilter Bildschirm) und Markierungen „Live“ / „Nur Aufnahme“ /
  „Zusätzlich“. Mikrofone als Zeile ohne Bild.
- **Mac-Gleichstand:** Live-Wahl für Mac-Kamera/iPhone-Kamera, Teilen-Menü
  im Raum wie unter Windows, Live-Ratenanpassung über VideoToolbox.
- **Aushandlung:** Native kündigt im SDP jetzt `profile-level-id=42e033`
  (Constrained Baseline, Stufe 5.1) statt `42e01f` an. Mit
  `level-asymmetry-allowed=1` ist das die Stufe, die native *empfängt*;
  vorher durften Browser an native höchstens Stufe 3.1 (720p) senden. Die
  Bibliothek vergleicht nur das Profil, nicht die Stufe – keine
  Aushandlungsänderung für ältere Gegenstellen.
- **Web-Client angeglichen:**
  - Live-Leiter des Browsers (nach dessen eigener GCC-Schätzung
    `availableOutgoingBitrate`, vier Stufen) reicht oben bis zur Quelle:
    Kamera bis 1920×1080 / 5 Mbit/s, Bildschirm bis 3840×2160 / 8 Mbit/s,
    jeweils höchstens 3840×2160 (native Empfangsgrenze). Untere Stufen wie
    bisher grob 640×360 bzw. 1280×720.
  - Die Option „Bildschirm für native Clients (max. 1280×720)“ entfällt: Der
    Bildschirm wird immer erst nach gesetzter Live-Hülle angehängt (der
    bewährte Ablauf, jetzt Standard), die Hülle hält die native Grenze ein.
  - Quellen zeigen „Live“ / „Nur Aufnahme“ (Kameras außer der Live-Kamera)
    und „Zusätzlich“; der Knopf heißt „Live senden statt nur aufnehmen“.
  - Gerätelisten (Quelle und Schnellmenü) lassen von anderen Quellen
    belegte Geräte weg; das Kamera-Schnellmenü wechselt die Live-Kamera.
  - Unverändert: Bildschirm teilen im Raum gab es im Web schon; eine Liste
    „Zuletzt verwendet“ hat der Web-Client nicht.
- **Fehler seit B23 gefunden (Browser-Gast-Test):** B23 hob die eigene
  Vorschau von 320×180 auf 1280×720 (später 1920×1080). Die Fernanzeige im
  Raum nutzt dieselbe Bildverkleinerung, der Kern nahm Anzeigebilder aber nur
  bis 320×180 an (`incoming_video::Frame::valid`) und verwarf jedes größere
  ohne Fehlermeldung. Damit blieben empfangene Kamera-/Bildschirmbilder über
  320×180 in nativen Räumen unsichtbar. Jetzt gilt eine gemeinsame Grenze
  `DISPLAY_WIDTH/HEIGHT` = 1920×1080, per Kompilierzeit-Prüfung an die
  Vorschaugröße gebunden; Regressionstest im Anzeige-Planer.
- **Decoder für 4K:** Ausgabepuffer Windows/macOS/Android von 4 auf 16 MiB
  (ein 4K-NV12-Bild ≈ 12,5 MB); echter Windows-Encoder→Decoder-Test für
  1080p und 4K.
- **Geprüft (B39-Stand):**
  - Kern 381/381; `live_camera`/`video_display` 74/74 und 52/52 nach dem
    Anzeigefix.
  - Browser-Gast-Test `scripts/native-screen-room-smoke.mjs` (echtes
    Web-Mesh über Vite, nativer Medienakteur, Edge 158), **beide SDP-Rollen
    bestanden**: Web-Bildschirm 3840×2160 unskaliert gesendet, nativ als
    1920×1080 angezeigt; Kamera, Ton, Empfangspause, Hochformat-Wechsel,
    Verbindungsneuaufbau. Vorher schlug er fehl (Fehler oben).
  - RTC-Interop `scripts/native-rtc-smoke.mjs` 4/4.
  - Web: Typprüfung ohne Fehler; Vitest 411/414. Die 3 Fehler in
    `session.test.ts` (`observeClock` fehlt im Test-Fixture) bestehen
    unabhängig von dieser Arbeit (fremde Änderungen vom 12./16.11.).
  - Smokes: der seit einem früheren Umbau fehlende Knopf „Screen-Live für
    Native“ wurde aus acht Skripten entfernt.
  - Nativer Gesamtlauf 1652/1 (bekannter iOS-Timeout seit B17).
- **Rollout 25.11. abends:**
  - Windows B39 (Release, eigenständig): 39.494.144 Byte, SHA-256
    `d66f263494335e38fa8114d47aedce2639947b2c669f6231242cdf9bf072213b`,
    auf AMBOSS nach `releases\2026-11-25-b39-standalone`, B38 per WM_CLOSE
    beendet und behalten, Start über das Startmenü, Fenster sichtbar
    (20:27 UTC).
  - macOS m14 (m13 plus 42 Dateien, Build auf PRIDE ohne Fehler; erstmals
    kompiliert: VideoToolbox-Ratenanpassung, Teilen-Menü):
    Binärdatei SHA-256 `fb3155c9…a781`, nach `~/Applications/LocalTake.app`
    installiert (m13 behalten), gestartet; Hauptfenster „LocalTake · Native“
    laut Fensterliste auf dem Bildschirm. Die AX-Startprüfung schlug fehl,
    weil der Bildschirm von PRIDE gesperrt war (AX zeigt dann keine Fenster).
## Mac sendet nichts in den Raum (B40, m15, 26.11.)

Pauls Rückmeldung 25.11., 16:05 (noch mit B38/m13): Im Testraum sieht PRIDE
keine fremden Bilder („Warte auf ein vollständiges Schlüsselbild“), AMBOSS
sieht von PRIDE kein Bild und hört keinen Ton; Livebild soll schon vor einer
Aufnahme fließen.

- **Bilder auf PRIDE:** das ist der in B39/m14 behobene Anzeigefehler seit
  B23 (größere empfangene Bilder wurden verworfen).
- **PRIDE sendet nichts – Ursache:** Die Auswahl im Studio gibt Live direkt
  nach dem Gerätewählen frei („gewählte Kamera wird im Raum gezeigt“). Unter
  Windows ist das Gerät dann schon eingetragen. Auf macOS (ebenso iOS,
  Android) kommt die Gerätewahl asynchron nach Rechte-/Geräteprüfung an:
  Zum Zeitpunkt der Freigabe gab es noch keine Kamera/kein Mikrofon, und der
  spätere Eintrag setzte die Livefreigabe zusätzlich auf „aus“. Der Mac nahm
  auf, sendete aber weder Bild noch Ton.
- **Behebung:** Die Regel steht jetzt im Modell statt im UI
  (`Choices::chosen_for_room`): Die erste gewählte Kamera bzw. das erste
  Mikrofon einer Art ist live, auf allen Plattformen und unabhängig vom
  Zeitpunkt. Ein Ersetzen behält die bisherige Wahl; ein ausdrückliches „Nur
  Aufnahme“ bleibt bei weiteren Geräten erhalten; Entfernen aller Geräte
  einer Art nimmt die Freigabe zurück. Vor dem Raum wird weiterhin nichts
  gesendet; Live beginnt mit dem Betreten des Raums, nicht erst mit einer
  Aufnahme.
- Tests: neuer Regressionstest im Modell; 16 Plattformtests, die die alte
  Regel „jede neue Wahl braucht eine eigene Livefreigabe“ festhielten,
  auf die neue Regel umgestellt (u. a. genau der Mac-Fall:
  `macos_camera`, `macos_microphone`).
- Pauls Rückmeldung 26.11., 10:00 („Webcam geht in den Einstellungen,
  hört beim Betreten des Raums auf“): gleiche Ursache. Im Raum öffnet die
  Leerlauf-Kamera nur für eine Livefreigabe oder eine eigene lokale
  Vorschau (`idle_video.rs`); ohne die verlorene Freigabe blieb sie zu.
- Geprüft: App-Gesamtlauf 1649/5 (3 bekannte iOS-Timeouts, 2
  zeitabhängige Android-Projektions-Raumtests, einzeln zweimal 21/21);
  `ui_smoke` vollständig bestanden (veraltete 320×180-Vorschauerwartung aus
  der Zeit vor B23 angepasst, Live-/Stale-UI-Prüfungen auf die neue Regel
  umgestellt).
- **Rollout 26.11. vormittags:** Windows B40 (39.494.144 Byte, SHA-256
  `7b96033a402c4a6f0ded20406bd87cbd23812e036ab368d11d5a694112f40002`) auf
  AMBOSS nach `releases\2026-11-26-b40-standalone`, über das Startmenü
  gestartet, Fenster sichtbar (10:29 UTC). macOS m15 (m14 plus 14 Dateien,
  Build ohne Fehler, Binärdatei SHA-256 `7fa66e6b…3b30`) auf PRIDE
  installiert und gestartet, Fenster sichtbar (10:27 UTC); m14 behalten.

## Automatischer Paartest PRIDE ↔ AMBOSS; Mac-Livebild abgewiesen (B41, m16, 27.11.)

Pauls Auftrag 26.11., 18:37: „Mach einen automatisierten Test mit PRIDE und
AMBOSS“.

- **Test:** `tests/room-pair/pair_tests.rs`, ignorierter Test
  `two_host_room_pair` (Windows und macOS). Normaler Raumakteur, echte
  Live-Encoder, WebRTC über das LAN, echte Decoder; über den normalen Server
  `https://record.lvl3.org` (natives HTTP ist nur lokal erlaubt; diese Regel
  bleibt). Ausschließlich erzeugte Quellen: Balkenbild (je Rechner andere
  Helligkeit) und Sinuston (440/660 Hz), stumme Ausgabe, keine Aufnahme.
  Rolle `host` erstellt den Raum, `guest` tritt per Einladung bei; jede Seite
  misst 20 s lang Bilder, Helligkeit, Decoderfehler und Ton der Gegenseite und
  meldet ihren eigenen Livezustand samt Fehlertext.
- **Ergebnisse:** Windows↔Windows (zwei Prozesse auf ENVY): je ≈147 Bilder,
  richtige Helligkeit, ≈18,7 s Ton. AMBOSS↔PRIDE (26.11. 20:31) und
  ENVY↔PRIDE (21:49): Windows→Mac 98 Bilder mit richtiger Helligkeit, aber
  **Mac→Windows 0 Bilder**; Mac-Ton kommt an.
- **Ursache:** Die Mac-Live-Kamera erzeugte H.264 im Profil Baseline
  (avcC `01 42 00 16`, Constraint-Byte 0x00). Der Live-Kern verlangt – wie
  in der Verbindung ausgehandelt (`42e0…`) – Constrained Baseline und wies die
  Konfiguration ab („H.264-Konfiguration nicht unterstützt“). Der Mac-Encoder
  selbst arbeitete fehlerfrei (Diagnosetest `mac_live_encoder_trace`: 60
  Bilder, 5 Schlüsselbilder, mit und ohne Ratenwechsel). Die allgemeine
  Fehlermeldung des Live-Workers überschrieb die eigentliche Ursache.
- **Behebung:** Mac-Livekamera und Mac-Livebildschirm fordern
  `kVTProfileLevel_H264_ConstrainedBaseline_AutoLevel` an (macOS 12+, auch
  nach dem Aufwärm-Reset). Originalaufnahmen behalten ihr bisheriges Profil.
  Die Live-Fehlermeldung nennt jetzt die vom Kern gemeldete Ursache mit.
  Prüfung auf dem Mac: avcC jetzt `01 42 c0 16`, Kern nimmt an, Live aktiv.
- **Zweite Ursache (Windows-Empfang):** Danach kamen die Mac-Bilder an, der
  Windows-Decoder gab sie aber erst nach ≈8 Bildern (≈0,5 s) aus und die
  Anzeige verwarf sie als zu alt (Frischegrenze 250 ms). Grund: VideoToolbox
  schreibt keine VUI-`bitstream_restriction`; ohne `max_num_reorder_frames`
  hält die Microsoft-MFT trotz Low-Latency-Modus einen vollen DPB. Ermittelt
  mit aufgezeichnetem Mac-Strom und lokalem Abspielen durch den echten
  Decoder. Ein Drain nach jedem Bild verlor die Folgebilder (verworfen).
- **Behebung:** `video_display_sps.rs`: Für Constrained Baseline (ohne
  B-Frames, Ausgabe- = Dekodierreihenfolge) ergänzt der Windows-Empfang im SPS
  `bitstream_restriction` mit `max_num_reorder_frames = 0`; alle anderen Bits,
  Slices und Pixel bleiben unverändert, HRD-SPS und andere Profile werden nicht
  angefasst. Mit dem aufgezeichneten Mac-Strom liefert jetzt jedes Eingabebild
  sofort ein Bild. Unit-Tests: Mac-SPS behält Geometrie, kein Doppelzusatz,
  fremde Profile/Müll unverändert, Exp-Golomb-Rundlauf.
- **Paartest AMBOSS ↔ PRIDE (27.11. 08:43 UTC, finale Stände):**
  PRIDE→AMBOSS 129 Bilder in 20 s, richtige Helligkeit, keine
  Decoderfehler, ≈19,5 s Ton; AMBOSS→PRIDE 143 Bilder, richtige Helligkeit,
  keine Decoderfehler; Mac-Livekamera aktiv ohne Fehler. Offen/Prüfgrenze:
  Ton Windows→Mac im Test nur ≈3,9 s von 20 s hörbar; die Mac-Testausgabe
  ist eine stumme Attrappe mit `sleep(20 ms)`-Takt (unter macOS bei
  Hintergrundprozessen ungenau), Paul hörte AMBOSS auf PRIDE bereits.
- Geprüft: App-Gesamtlauf 1654/3 (bekannte iOS-Timeouts).
- **Rollout 27.11.:** Windows B41 (39.500.800 Byte, SHA-256
  `bc1a2295df5bcd75d7d427e9f4ccaab2de56c15e3cc8572b36ee7abfe5be779b`) auf
  AMBOSS nach `releases\2026-11-27-b41-standalone`, gestartet, Fenster
  sichtbar (08:56 UTC). macOS m16 (m15 plus 10 Dateien, Binärdatei SHA-256
  `9119db56…8099`) auf PRIDE installiert und gestartet, Startseite per AX
  bestätigt (08:45 UTC); B40/m15 behalten. Mac-Wachhalten (`caffeinate`)
  danach beendet.

## Web ↔ Windows/Mac im selben Raum (B42, m17, 27.11.)

Pauls Auftrag 27.11., 09:22: „Mach so lange weiter bist du keine Fehler mehr
hast. Mach auch tests zwischen Web und Windows/MAC. Verwende dafür gerne Edge
auf ENVY.“

- **Aufbau:** Edge 158 auf ENVY mit Wegwerfprofil und den synthetischen
  Studioquellen (Testkamera, 440-Hz-Ton; keine Brio, keine Sensoren), aktueller
  Web-Client per Vite (`npm run dev:client`). Der Signalisierungsverkehr geht
  über `work/task218-web-proxy.mjs` (lokal statt Server auf 43170, Origin auf
  den Koordinator umgeschrieben) an `https://record.lvl3.org`; die native Seite
  ist der Paartest (`two_host_room_pair`) auf ENVY (Windows) bzw. PRIDE.
  Treiber: `work/task218-web-pair.mjs` (misst über `getStats`, Videoelemente
  und eine WebRTC-Ereigniszeitleiste), Läufe: `work/task218-webpair-envy.ps1`.
  Beide Rollen (Web erstellt den Raum / natives Gerät erstellt ihn).
- Der Paartest misst jetzt exakt: dichtes Abfragen, Bilder je Sekunde, Ton je
  Sekunde, Zeit bis zum ersten Bild/Ton, eigene erzeugte Bilder, Farbkanäle,
  empfangene Parametersätze und Einheiten (`received-units.bin`, offline
  abspielbar mit `recorded_room_stream_color`); das Ergebnis wird vor dem
  Verlassen geschrieben, das Verlassen separat gemessen.

Gefundene und behobene Fehler:

1. **Fernbild nativ nur ≈7 Bilder/s** (Web sendet 30, Mac/Windows 15). Zwei
   Grenzen aus der 320×180-Vorschauzeit: höchstens eine RGB-Wandlung je Quelle
   alle 100 ms, und nur **ein** wartendes Bild je Quelle – solange es auf die
   Lippensynchronität (Ton) wartete (bis 200 ms), wurde nichts Neueres
   vorbereitet. Jetzt: begrenzte Warteschlange je Quelle (6 Bilder = längste
   Wartezeit bei 30/s; zusammen höchstens 6 volle Anzeigebilder ≈37 MB), jedes
   Bild wird zu seiner eigenen Zeit gezeigt, älteste zuerst; Wandlungstakt im
   Mittel ≤ 30/s mit einem Intervall Vorlauf gegen Netzschwankungen
   (`video_display_schedule.rs`, `video_display.rs`). Ergebnis: Web→Windows
   563–601 Bilder in 20 s (vorher 143–152), Web→Mac 576.
2. **Webbild auf Windows zu hell/flau** (dunkle Flächen ≈+16). Der Browser
   signalisiert sRGB-Übertragung (VUI transfer 13, Vollbereich, BT.709); die
   Microsoft-MFT nennt keine Übertragungsfunktion, und die mit der Aufnahme
   geteilte Auswertung des Ausgabetyps ergänzt dafür BT.709. Dadurch wurde die
   explizite SPS-Angabe nie verwendet und eine 709→sRGB-Kurve angewendet.
   Jetzt gilt bei fehlender MFT-Übertragung die explizite, in Matrix und
   Bereich übereinstimmende SPS-Angabe (`video_display_windows_color.rs`);
   ohne SPS-Angabe bleibt alles wie bisher (native Ströme signalisieren
   BT.709/begrenzt ausdrücklich und sind unverändert). Ergebnis: Windows
   zeigt das Webbild mit Mittel 54, wie Edge selbst (54) und der Mac (53);
   vorher 69.
3. **Natives Gerät trat einem Webraum oft erst nach 5–25 s bei.** Nicht die
   Verbindung (ICE/DTLS/SCTP und beide Datenkanäle standen nach ≈0,3 s,
   Edge-Zeitleiste), sondern die Raumuhr: nach dem Willkommen fünf Proben im
   150-ms-Abstand, danach nur alle 5 s; synchron erst mit drei Antworten
   höchstens 10 ms über der schnellsten. Bei Internet-Schwankung reichten fünf
   oft nicht, jede weitere Probe kostete 5 s (gemessen 0,8/5,3/10,4/15,6/25,4 s).
   Jetzt bis zu 35 weitere Proben im 150-ms-Abstand, solange nicht synchron
   (≤ 40 Nachrichten; Server erlaubt 300 je 10 s). Ergebnis: Beitritt
   0,9–3,1 s in allen Läufen.

Endstand (Web = Edge auf ENVY, je 20 s Messfenster):

| Richtung | Bilder | Helligkeit | Ton |
| --- | --- | --- | --- |
| Web → Windows (7 Läufe, beide Rollen) | 561–594 (≈30/s) | 54 (Quelle 54) | 94–100 % |
| Windows → Web | 288–302 (15/s) | 61 (Quelle 60) | durchgehend, 0 verdeckt |
| Web → Mac (pair8/9) | 576 (≈29/s) | 53, Kanäle 39/39/81 | 99 % (11:06), 68 % (12:36, s. u.) |
| Mac → Web (pair8, 11:06) | 291 (15/s) | 206 (Quelle 190 + Balken) | durchgehend, 0 verdeckt |

Prüfgrenzen:

- Der Mac-Paartest muss mit `taskpolicy -t 0 -l 0` laufen: als
  Hintergrundprozess bündelt macOS sonst seine Timer, und die synthetischen
  Quellen/Ausgaben liefen nur zu ≈60 % (Ton) bzw. 11 Bilder/s – ein
  Testartefakt, die App wird von CoreAudio/AVFoundation getaktet.
- 12:36–12:38 UTC sendete der Mac auch so nur ≈10,5 Bilder/s und halben Ton,
  gleichmäßig; Paul arbeitete währenddessen am Mac (Teams, Riverside,
  `suggestd` bei 100 % CPU). Der Sendepfad ist zwischen dem sauberen Lauf
  11:06 und diesem unverändert (B42 ändert Empfang und Uhrproben).
  Danach war PRIDEs Agent nicht mehr erreichbar; der Lauf „Mac erstellt den
  Raum, Web tritt bei“ fehlt deshalb.
- Kein Brio-/Sensortest (Ticketregel); Edge im Headless-Modus.
- Prüfungen: Kern 378/378 (`--features rtc,originals`), App 1656/2 (die
  bekannten iOS-Zeitüberschreitungen), `video_display` 56/56.
- **Rollout 27.11.:** Windows B42 (39.502.336 Byte, SHA-256
  `a3cb8d5c3c71ae37b502110082290a5ce3e2e19147e113116dc46819f5c73f0a`) auf
  AMBOSS nach `releases\2026-11-27-b42-standalone`, über den Startmenüeintrag
  gestartet, Fenster sichtbar (12:40 UTC); B41 läuft nicht mehr (regulär
  geschlossen), bleibt erhalten. macOS m17 (m16 plus 9 Dateien, Binärdatei
  SHA-256 `7600f0ca92c04f28398302e5a94ac9c8ee7d6661968d0e04df63aafac7b7e44a`)
  auf PRIDE gebaut, nicht installiert (PRIDE ab 12:38 UTC nicht erreichbar);
  ersetzt durch m18.

## Android im Emulator auf AMBOSS (TASK-0260 → B43, m18, 27.11.)

Pauls Kommentar 27.11., 09:23: Android-Emulator auf AMBOSS, Findings per
eigenem Ticket mit GPT-6.2-Sol, danach selbst beheben. TASK-0260 (isoliertes AVD
`LocalTakeFindings`, APK B42, Emulatorkameras/-ton, Edge mit Fake-Geräten) lieferte
9 Findings; abgenommen und archiviert. Behebungen:

1. **Kamera blieb leer und blockierte die Aufnahme (hoch).** Ursache per
   `dumpsys media.camera` im selben AVD: Sensor 90°, nur querformatige
   YUV-Rohgrößen (≤1280×720, 1856×1392), REALTIME, 30 fps vorhanden. Live
   (1280×720) und Original (Raumqualität) fordern querformatiges Aufrechtbild an;
   bei 90/270° wird daraus roh 720×1280, das keine Telefonkamera anbietet →
   `FORMAT` vor `openCamera`. Das trifft praktisch jedes Telefon (bisher ohne
   physischen Test, 759). Jetzt: Sensorlage beim Erstellen der Routen gelesen
   (nur Metadaten), bei 90/270° aufrechtes Hochformat (Achsen getauscht) für Live
   und Original; Java-Grenzen von Kamera/Encoder/Decoder auf lange/kurze Kante
   (wie Bildschirm und Rust-Settings). Zeitstempel-/Format-Prüfungen unverändert.
2. **Webbild schwarzweiß, Dekoderausfall beim Qualitätswechsel (hoch).**
   MediaCodec kennt keine sRGB-Übertragung (VUI 13) und Codec2 meldete
   Standardwerte (Standard 4). Die rohen Ebenen beschreibt jetzt die explizite
   SPS (gemeinsamer Leser `video_display_vui.rs`, auch für Windows); ohne SPS
   wie bisher nur vollständige MediaCodec-Angaben. Neuer Dekoder nach
   Schlüsselbild bekam keine Eingabe sofort: Eingabewartezeit 20 ms.
3. **FM-Tuner als Standardmikrofon (hoch).** Android-Eingänge: Headsets,
   internes Mikrofon, übrige, zuletzt Tuner/Telefonie/Bus/IP/Remote-Mix.
4. **System-Zurück verließ App und Raum (hoch).** Zentrale Zurück-Behandlung:
   schließt Statusdetails, Seitenleiste (Teilnehmer/Chat), Unterseiten; im Raum
   bleibt man (Verlassen nur ausdrücklich); außerhalb auf der Startseite wie
   üblich.
5. **Falsche Meldung „bereits geöffnet“ bei Ordnerwahl (mittel).** Nur eine
   tatsächlich gehaltene Sperre heißt „bereits geöffnet“; nicht unterstützte
   Sperren (geteilter Android-Speicher) melden jetzt den Grund und empfehlen den
   App-Speicher (`OriginalError::Locking`).
6. **Einladungslink öffnet Chrome (mittel): offen.** Braucht Android App Links
   (`assetlinks.json` auf record.lvl3.org) oder einen Web-Knopf „In der App
   öffnen“ – Server-/Web-Rollout, nicht ohne Auftrag. Einfügen des Links geht.
7. **Mikrofonfrage sofort erneut; „Raum und Medien werden geschlossen“ ohne
   Raum (mittel).** Jede Berechtigung höchstens einmal je Kette; ohne offenen
   Raum heißt es „Anwendung pausiert …“.
8. **Abgeschnittene Exportaktion/Beschriftungen (mittel).** „Sitzung
   exportieren“ auf schmalen Breiten in eigener Zeile; geteilte Knopfreihen
   zeigen bei Platzmangel nur das Symbol (Bedienhilfe-Name bleibt).
9. **TalkBack-Baum leer (mittel): offen.** Slint-Android-Backend ohne
   AccessKit-Anbindung; Rahmenwerksgrenze.

Prüfungen: App 1660/1 (bekannte iOS-Zeitüberschreitung), Kern 378/378.
Ein Test erwartete die alte Eingangsreihenfolge; sein Fehlschlag unter
gehaltener Sperre brach den Testprozess ab (0xC0000409) – angepasst.
Builds: APK B43 `402b3bec…73ac` (44.368.593 Byte), Windows B43
`ff2afa6a…e6a1` (39.688.704 Byte), macOS m18 (m17 + 22 Dateien; zwei nur für
Windows/Android kompilierte Dateien haben auf dem Mac noch die gleichwertige
`crate::`-Pfadschreibweise). Nachprüfung der Android-Behebungen im Emulator:
eigenes Ticket (GPT-6.2-Sol); Rollout danach.

## Android ↔ Edge im Emulator auf ENVY (TASK-0261 → B44, m19, 27.11.)

Die Nachprüfung (TASK-0261, abgenommen) bestätigte Layout, Mikrofonreihenfolge,
Berechtigungskette und Ordnermeldung; Zurück verließ nach Popup-Menüs weiter die
App, die Kamera brach mit `OVERRUN` ab. Danach Paarläufe auf ENVY: Edge als
Host (synthetische Quellen), die App als Gast im Emulator (`emulator-5572`,
Emulatorkamera/-ton). Gefunden und behoben:

1. **Zurück verließ nach Popup-Menüs die App.** Slint liefert `Back` nur an
   die fokussierte FocusScope-Kette; nach einem Menü hatte nichts den Fokus.
   Die Zurück-Ebene behandelt die Taste jetzt auch selbst, bekommt den Fokus bei
   jedem Seiten-/Raumwechsel und nach 100 ms erneut. Im Emulator geprüft.
2. **Lobby-Kamera nach einer Pause verloren** („Für diesen Raum keine Kamera
   gewählt“, Kameraknopf grau). Eine Pause entzieht die Kamerafreigabe (richtig),
   der Eintrag blieb aber entwertet stehen. Jetzt wird eine entwertete
   Lobby-Wahl bei Rückkehr (Resume/Fenster) über denselben Weg wie ein Tippen neu
   gewählt – mit aktueller Liste, Berechtigung und Vordergrund. Eine Raumfreigabe
   wird nie wiederbelebt (bestehender Test unverändert).
3. **Live-Kamera brach unter Last ab.** Erst `OVERRUN` (Verbraucher belegt),
   dann `Timestamp`: Live übersprungene Bilder verletzten die Lückenregel von
   2,5 Bildabständen (Kamerauhr und gemeinsame `Timeline`). Live überspringt
   jetzt Bilder ohne Sequenznummer und erlaubt Lücken bis 1 s; **Aufnahmen
   behalten 2,5 Bildabstände** (verlorene Bilder bleiben ein Fehler). Gilt für
   Live auf allen Plattformen (nur toleranter).
4. **Ein einzelner verdrängter Uhrenlesevorgang beendete die Kamera**
   (8,6 ms Klammer > 5 ms). Bis zu vier Leseversuche; die 5-ms-Grenze bleibt.
5. **Raumleiste und Statuszeile breiter als ein 360-px-Telefon.** Die
   Statuszeile hatte feste Textbreite plus „Details“-Knopf und verbreiterte die
   ganze Raumspalte (Kacheln, „Verlassen“ abgeschnitten). Jetzt schrumpft die
   Statuszeile (Text gekürzt, öffnet selbst die Details), „Details“ entfällt
   schmal; schmale Raumleiste (Aufnahmefeld 68, Verlassen 60, Knöpfe 52 bzw. 48
   mit Teilen-Knopf).
6. **Dekodereingabe:** bis zu fünf begrenzte Versuche statt zwei.

Ergebnis Android → Edge: Bild im Hochformat (Edge 202×360), 65 Bilder in
120 s ohne Verlust, Lauf `ok`. Die niedrige Rate ist der Emulator: das x86_64-AVD
führt die arm64-App über `libndk_translation` aus.

Grenzen dieses Prüfwegs:
- **Edge → Android ohne Bild im Emulator.** Unter der Übersetzung dauert das
  Dekodieren länger als die 250-ms-Frische des Empfangs („Android-Dekoderausgabe
  blieb über die Empfangsfrist aus“); die Frischeregel wurde nicht gelockert.
  Damit ist auch die Farbe des Webbilds auf Android hier nicht sichtbar prüfbar.
  Nötig: echtes Telefon oder ein x86_64-Build der normalen App (das Buildskript
  bietet x86_64 nur für die isolierte Kamerasonde).
- 1080p-Hochformat lehnt der Emulator-Encoder ab (AVD-Profil), 720p läuft.
- Debug-APKs schreiben Endgründe von Kamera, Kamerauhr und Empfangsdekoder ins
  Logcat (`LocalTakeAudio`/`LocalTakeCamera`); Release unverändert.

Prüfungen: App 1631/0 (ohne die 33 iOS-Simulationstests, die unter Windows
bekannt in Zeitüberschreitung laufen), Kern 378/378; neue Tests für die
Lobby-Wahl nach Pause, Live-Lücken (Uhr und `Timeline`) und die Leseversuche.
Web ↔ Windows nach den Änderungen erneut (Windows Host, Edge Gast): 567 Bilder
in 20 s (≈30/s), Farbe 54 wie vorher, keine Dekoderfehler, Ton; Edge `ok`
(297 Bilder, gleiche Werte wie die B42-Läufe).

Builds und Rollout (27.11., ein gemeinsamer Rollout):
- **Windows B44** `af9371cf…f140` (39.724.544 Byte) auf AMBOSS unter
  `releases\2026-11-27-b44-standalone`, Startmenüeintrag umgestellt, B42 per
  `WM_CLOSE` beendet (kein offener Raum), über den Startmenüeintrag gestartet,
  Fenster sichtbar.
- **macOS m19** (m18 + 19 Dateien, Binärdatei `4d908a8f…dfde2`) auf PRIDE
  installiert, vorheriges Bundle behalten, über LaunchServices gestartet. Der
  Bildschirm war gesperrt; die Bedienhilfe-Prüfung sah deshalb kein Fenster,
  der Window-Server zeigt „LocalTake · Native“ auf dem Bildschirm.
- **APK B44** (Debug-signiert) nur im ENVY-Emulator; nicht verteilt.

## Echte Kamera, App-Links, Deploy und Commit (B45, m20, 30.11.)

Pauls Antworten 30.11. auf die Liste offener Punkte: immer deployen dürfen,
App-Links umsetzen, alles committen und pushen, jetzt mit echter Kamera testen,
Mac-Lauf nachholen.

**Echte Kamera (Brio an ENVY).** Der Paartest kann jetzt ausdrücklich eine
echte Kamera über den normalen Studioweg wählen
(`LOCALTAKE_PAIR_REAL_CAMERA`, Mikrofon bleibt synthetisch) und als Host eine
gemeinsame Aufnahme führen (`LOCALTAKE_PAIR_RECORD_SECONDS`). Windows-Host mit
Brio, Edge als Gast mit Diagnosespeicher, 15 s Aufnahme:
- **Fehler gefunden:** Die Kameraspur war jedes Mal unvollständig
  („Spur oder Aufnahmezeitraum nicht vollständig verifiziert“): Ton ab dem
  gemeinsamen Start, erstes Kamerabild 1,0 s später. Media Foundation startet
  das Gerät erst mit dem ersten `ReadSample`, und das kam erst zur Startzeit;
  die Brio braucht ≈1 s bis zum ersten Bild. Mit synthetischen Quellen nie
  sichtbar. **Behoben:** Kamera (Media Foundation und DirectShow für
  Capture-Karten) läuft ab „vorbereitet“, Bilder vor dem Start werden verworfen
  (nie aufgenommen). Danach: Video 14,00 s / Ton 14,06 s, beide vollständig,
  erstes Kamerabild 1,2 ms nach dem Ton; Original 1920×1080, 30 Bilder/s,
  20 Mbit/s.
- Live an Edge: Brio-Bild bis 1920×1080, 15 Bilder/s, auch nach der Aufnahme.
  **Offen:** Beim Start und Ende einer Aufnahme steht das Livebild ≈2 s, weil
  die Kamera zwischen Live-Quelle (720p) und Aufnahmequelle (1080p) übergeben
  wird und die Brio neu anläuft. Die Aufnahme ist davon nicht betroffen; zum
  Beheben müsste eine Kameraquelle Live und Aufnahme gemeinsam bedienen.
  Bilder vor dem Start gehen jetzt bereits an Live und eigene Vorschau.

**Mac erstellt den Raum, Web tritt bei** (pair10 = m19-Quelle): Mac empfängt
559 Bilder in 20 s (≈30/s), Farbe 53, keine Dekoderfehler, eigene Kamera und Ton
aktiv; Edge empfängt das Mac-Bild; Raum sauber geschlossen.

**Einladungslink öffnet die Android-App.** Einladungen lauten jetzt
`https://record.lvl3.org/join#room=…&invite=…` (Web und nativ; der Server
liefert unter `/join` den Web-Client, alte `/#…`-Links gelten weiter). Die App
beansprucht nur `/join` als verifizierten App Link (`autoVerify`), der Server
liefert `/.well-known/assetlinks.json` (Paket `org.localtake.studio`,
Debug-Schlüssel `B2:B8:8E:…:A7:D2`). Der Link füllt nur das Beitrittsformular
(„Mit Einladung“); Beitreten bleibt ein Tippen. Im Emulator geprüft: Kaltstart
und ein zweiter Link bei laufender App (`onNewIntent`) füllen das Formular.
Eine mit einem anderen Schlüssel signierte APK würde nicht verifiziert.

**Web-Tests:** die drei seit dem 12./16.11. fehlschlagenden Fälle in
`tests/session.test.ts` (Testattrappe ohne `observeClock`) behoben; Vitest
414/414.

**Commit und Push:** `ba5b7c4` auf `main` (1224 Dateien, alle bisherigen
Änderungen einschließlich der fremden aus TASK-0155; keine `.env`, Schlüssel,
Aufnahmen oder `work/`). Der verwaiste Git-Indexlock vom 14.11. wurde entfernt.

**Deploy (30.11., 11:23 UTC):** record.lvl3.org läuft inzwischen auf HEAD
(`/srv/head/localtake`, Abbild per ID gepinnt; `dock.lvl3.org` existiert nicht
mehr). Abbild `task0218-localtake/web:ba5b7c4a2517` (`2ba8ed5f…`) aus genau dem
gepushten Stand, auf HEAD gedrosselt gebaut (2 CPU, 3 GB). Vorher Probelauf in
einem Wegwerf-Container (`/healthz`, `/join`, `assetlinks.json`), keine
offenen Raumverbindungen, dann nur die gepinnte Web-Abbild-ID in
`compose.yaml` getauscht (Sicherung daneben) und nur `web` neu erstellt;
Umgebung, Schlüssel, Volumes, TURN und Caddy unverändert. Öffentlich:
`/healthz` 200, `/join` liefert den Web-Client, `assetlinks.json` als
`application/json`, neue Web-Oberfläche im ausgelieferten Bundle. Android
(Emulator) meldet danach `record.lvl3.org: verified`; ein `/join`-Link ohne
Paketangabe öffnet LocalTake, `https://record.lvl3.org/` weiter Chrome.
Windows ↔ Web gegen den neuen Server: 549 Bilder in 20 s, Farbe 54, Ton
vollständig, Einladung bereits mit `/join`.

**Rollout:** Windows **B45** `0b83aeaf…d1b7` (39.727.104 Byte) auf AMBOSS
(`releases\2026-11-30-b45-standalone`, B44 per `WM_CLOSE` beendet, kein
offener Raum, Startmenü umgestellt, Fenster sichtbar). macOS **m20**
(m19 + 12 Dateien, Binärdatei `3d2998b5…dc1a3`) auf PRIDE, vorheriges Bundle
behalten; Bildschirm gesperrt, Fenster laut Window-Server sichtbar.

Prüfungen: App 1631/0 (ohne iOS-Simulationstests), Kern 378/378, Server
17/17, Web-Typprüfung und Vitest 414/414.

**Nachtrag 30.11. nachmittags (Pauls Rückmeldung mit Bildschirmfotos):**
- **„Aufnahme freigeben“ entfernt.** Im Web musste jede Person nach der
  Geräteprüfung zusätzlich „Aufnahme freigeben“ einschalten, sonst blieb
  „Aufnehmen“ beim Host gesperrt (nativ gab es den Schritt nie). Jetzt ist man
  nach bestandener Geräte-/Ordnerprüfung aufnahmebereit; die Lobby sagt „Du
  wirst aufgenommen, sobald der Host startet“. Abschalten bleibt bewusst in den
  Einstellungen möglich („Mich aufnehmen“); nur dann erscheint im Raum „Du
  wirst nicht aufgenommen · Doch aufnehmen“. Geprüft: Edge-Gast ohne jeden
  Schalter, Windows-Host startet die gemeinsame Aufnahme sofort, beide Spuren
  vollständig gesichert.
- **Fehler „Failed to load worklet module script … (HTTP status: 429)“
  behoben.** Der Server begrenzte alle Anfragen auf 120 je Minute und
  Absenderadresse. Hinter Caddy auf HEAD haben alle Nutzer dieselbe Adresse –
  alle teilten sich also 120 Anfragen pro Minute, und das Audio-Worklet für
  die Aufnahme bekam 429. Jetzt sind statische Dateien und `/healthz`
  unbegrenzt, und Anfragen vom Proxy im privaten Container-Netz werden nach der
  vom Proxy gesetzten `X-Forwarded-For`-Adresse gezählt (öffentliche oder
  Loopback-Absender können sich keine eigenen Zähler aussuchen). Neuer
  Servertest. In Produktion geprüft: 250 schnelle Abrufe des Worklets, alle
  200.
- Commit `22c788d`, Abbild `task0218-localtake/web:22c788ddc5d8`
  (`ab92e4f6…`) auf HEAD ausgerollt (kein Raum offen, nur das Web-Abbild
  getauscht). Server 18/18, Web 414/414.

## Downloads, Sitzungsanalyse, Schlüsselbilder im Export (01.12.)

- **Desktop-Clients:** liefen auf AMBOSS und PRIDE nicht; B45 bzw. m20 (aktueller
  nativer Stand) gestartet, Fenster sichtbar.
- **„App laden“ auf der Website** (`DownloadButton.vue`, `core/downloads.ts`):
  schlägt das Paket des eigenen Systems vor (Windows, macOS, Android; iPad/
  iPhone/Linux: Hinweis auf den Browser), listet alle anderen mit Größe und
  Installationshinweis (unsigniert: SmartScreen/Gatekeeper). Pakete und
  `manifest.json` liegen auf HEAD unter `volumes/downloads`, schreibgeschützt
  nach `/app/dist/client/downloads` eingebunden (einmalige Compose-Änderung,
  Sicherung daneben); Austausch ohne neues Abbild. In Produktion geprüft: alle
  drei Pakete mit passender Prüfsumme.
- **Sitzungsanalyse TASK-0264** (AMBOSS, GPT-6.2-Sol): Sitzung „AbnahmeTest“
  (PC über Browser mit Capture-Karte 4K + Shure MV6, MacBook Air über Browser).
  Alle vier Spuren vollständig, 211/211 Segmente bytegenau und dekodierbar,
  keine Lücken zwischen Segmenten, Ton lückenlos, Stille/Schwarz nur in den
  protokollierten Stummschaltungen. Laptopkamera mit unruhiger Bildanlieferung
  (14 Abstände > 50 ms, max. 86 ms, Bildzahl stabil). Versatz an den
  Spurgrenzen 2–54 ms bei ≈ 25 ms Uhrunsicherheit, kein messbarer Drift.
- **Fehler gefunden und behoben:** Im Export wurden Schlüsselbilder mitten in
  einem MP4-Fragment (z. B. nach einer Kamera-Stummschaltung) als normale
  Bilder markiert – Fehler in mediabunny 1.60 (Fragment-Flags). Jetzt beginnt
  jedes Schlüsselbild ein eigenes Fragment (`export/mp4-remux.ts`),
  Regressionstest prüft die `trun`-Flags (`3aecd91`). Bereits erstellte Exporte
  behalten den Fehler (nur Springen im Player betroffen, Bild vollständig).
- Deploy `3aecd91` (Abbild `caf24321…`) auf Pauls Freigabe trotz offener
  Browserverbindungen. Web 417/417.

## Mac-Geräte im Hauptfenster, Windows-Neuzeichnen (B46, m21, 01.12.)

- **Mac-Rechte gingen bei jedem Build verloren:** Ad-hoc-Signatur ⇒ die
  Anforderung von TCC war der cdhash. Jetzt stabile eigene Identität
  „LocalTake Development“ (Schlüsselbund nur für die Signatur), Freigaben
  einmal zurückgesetzt; folgende Builds behalten sie.
- **Kamera/Mikrofon in der Vorschau, aber im Hauptfenster „Kamera wählen …“
  (PRIDE):** Die Mac-Quellenwahl aktualisierte nur die Quellenliste, nicht die
  Felder im Hauptfenster. Jetzt läuft jede Mac-Auswahl über
  `DeviceUi::selected` wie unter Windows; Regressionstest in
  `camera_source_tests.rs` (scheitert ohne die Korrektur).
- **Windows: nach Minimieren blieben Teile schwarz:** Slints Softwarerenderer
  zeichnet nur geänderte Bereiche; nach dem Wiederherstellen erschienen nur
  Kamerabild und Pegel. `window_repaint.rs` erkennt das Wiederherstellen und
  erzwingt zwei vollständige Bilder (Hintergrundwechsel unter der
  Wahrnehmungsgrenze). Echtfenster-Probe (`work/task218-minimize-probe.ps1`,
  Wegwerfprofil): B45 81–84 % abweichend (schwarz), korrigiert 1,6–2,6 %
  (nur Livebild und Pegel). Größe ändern und DPI-Wechsel zeichnen ohnehin
  vollständig; Überdecken durch andere Fenster verliert unter DWM nichts.
- **Web: Raumlink ohne Ordnerrecht:** Öffnete man einen gespeicherten Raumlink,
  während der Browser die Schreibfreigabe des gemerkten Aufnahmeordners
  verloren hatte, trat der Client trotzdem bei und blockierte den Raum mit dem
  Ordnerdialog (Einstellungen unerreichbar). Jetzt wartet der Linkbeitritt auf
  die Ordnerprüfung; ohne Freigabe erscheint die Startseite mit Einladung und
  „Erneut freigeben“ in der Ordnerzeile, beigetreten wird danach wie gewohnt.
  Der Ordnerdialog erscheint nur noch im Raum. Test
  `tests/room-link-folder.test.ts` (scheitert ohne die Korrektur).

## Sitzung PRIDE/AMBOSS/Browser am Abend (B47, m22, 01.12.)

- **Mac-Kameraspur fiel beim Aufnahmestart aus** („Gewähltes Kameraformat wird
  nicht direkt unterstützt“; einzige Mac-Kameraaufnahme auf PRIDE überhaupt).
  Messung an der echten MacBook-Air-Kamera (Probe mit LocalTakes eigener
  Freigabe, nur Metadaten): Dauer je Bild 3333/100000 bzw. 3334/100000 s statt
  genau 1/30, erstes Bild 1/60 s, die ersten fünf Bilder mit sRGB- statt
  709-Kurve. Die Originalprüfung verlangte exakt 1/30 und 709 ab dem ersten
  Bild. Jetzt: Dauer bis 100 µs um den Bildabstand gilt als Bildrate; vor dem
  ersten angenommenen Bild werden bis zu 30 solcher Anlaufbilder verworfen,
  danach bleibt jede Abweichung ein Spurfehler.
- **Eigenes Bild auf dem Mac erst nach Kamera aus/an:** dieselben sRGB-
  Anlaufbilder beendeten das Livebild sofort; jetzt werden sie (begrenzt)
  verworfen.
- **AMBOSS-Kamera auf dem Mac schwarzweiß:** Windows sendet Kamera-Livebilder
  ohne Farbbeschreibung; der Mac zeigte dann bewusst nur Luma. Der Mac folgt
  jetzt der Windows-Regel (B29): fehlende Primärfarben/Kurve = BT.709, fehlende
  Matrix aus der SPS des Stroms, sonst BT.709; BT.601-Primärfarben (SMPTE-C,
  EBU) werden angenommen. Ausdrücklich andere Werte bleiben Luma.
- **Browser: „Ansicht“ öffnete nichts** (Fokus/Raster daher nicht wählbar):
  `ControlButton` gab das Klickereignis nicht weiter, reka-ui las
  `event.button` von `undefined`. Mit drei Edge-Teilnehmern geprüft: Menü
  öffnet, Fokus/Raster wechseln, Klick auf jede fremde Kachel fokussiert sie.
- **Windows: Bildschirm teilen während der Aufnahme:** Eine Aufnahme ohne
  Bildschirm sperrt das Teilen nicht mehr; der Bildschirm geht sofort live und
  wird ab der nächsten Aufnahme aufgezeichnet (wie im Browser). Ein Bildschirm,
  der Teil der laufenden Aufnahme ist, bleibt bis zum Stopp fest.
- **Übertragung im nativen Client sichtbar:** je Teilnehmer ein Fortschritts-
  balken mit Prozent (Bytes der aktuellen Aufnahme gegen die angebotene
  Gesamtgröße, auf Sender- und Hostseite) und nach der Bestätigung des Hosts
  ein grüner Haken „Gesichert“. Der Balken ist nur Anzeige; gesichert heißt
  weiterhin erst der bestätigte Zielbeleg.

## Pauls Rückmeldung vom 02.12. (B48, m24)

- **Schnelles Minimieren/Wiederherstellen ließ das Fenster wieder schwarz:**
  Die 250-ms-Abfrage von B46/B47 sah ein kurzes Minimieren nie. Unter Windows
  kommt das Wiederherstellen jetzt aus den Fensternachrichten selbst
  (`WM_SIZE` minimiert → wiederhergestellt, Fenster-Subclass), danach zwei
  vollständige Bilder. Echtfenster-Probe mit 80 ms minimiert: B47 81 % schwarz
  in einer von drei Runden, korrigiert < 1 %.
- **Lobby-Knöpfe ohne Beschriftung:** In der zweispaltigen Lobby (breites
  Fenster) blieb für drei Knöpfe zu wenig Platz; sie zeigten nur Symbole.
  „Einstellungen“ stand doppelt (auch im Kopf) und ist aus der Zeile entfernt;
  „Geräte“ und „Bildschirm“ haben nun Platz für ihre Beschriftung.
- **Browser-Kamera auf Windows schwarzweiß (B49):** Die Windows-Anzeige
  verlangte vollständige Farbangaben mit BT.709-Primärfarben; Browserkameras
  liefern oft keine Farbbeschreibung oder BT.601-Primärfarben. Wie auf dem Mac
  gilt nun nur für die Anzeige: ausdrückliche SPS-Angaben zuerst, sonst die
  Decoderangaben großzügig (SMPTE-C/EBU zulässig, Fehlendes = BT.709, Bereich
  aus dem Decoder). BT.2020/HDR bleiben Luma. Aufnahme unverändert. Test
  `lenient_display_color_…`.
- **Firewall-Abfrage bei jedem Update:** Jede Version lag in einem eigenen
  Ordner; Windows merkt sich die Freigabe je Programmpfad (AMBOSS hatte je eine
  Regel für B39, B46, B47, B48). Ab B49 liegt das Programm auf AMBOSS unter
  einem festen Pfad (`%LOCALAPPDATA%\Programs\LocalTake\localtake-native.exe`,
  Versionen weiter als Kopie unter `releases\`); einmal zulassen genügt.

## Pauls Rückmeldung vom 02.12. mittags (B51, m27, APK B51)

- **Kurze graue Aussetzer statt eingefrorenem Bild (Windows, macOS):** Jeder
  kurze Stream-Reset (verspätetes Paket, Paketverlust, volle Warteschlange)
  verwarf das zuletzt gezeigte Bild. Jetzt bleibt es stehen, bis nach dem
  nächsten Schlüsselbild ein neues kommt. Grau bzw. ein Hinweis erscheint nur
  noch bei echtem Fehler, Pause oder neuer Quelle. Ältere Epochen können das
  stehende Bild weiterhin nicht überschreiben (Tests `incoming_video_tests`,
  `media_clock_tests`).
- **Einzelner Dekoderfehler beendete die Quelle dauerhaft:** Dafür gibt es
  jetzt eine Wiederaufnahme auf allen Plattformen. Ein Fehler öffnet den
  Dekoder beim nächsten Schlüsselbild neu; das letzte Bild bleibt stehen. Erst
  drei Fehler innerhalb von 10 s ohne neues Bild zeigen die Meldung.
- **Android: kein Fernbild, „Video-JNI fehlgeschlagen“, „Dekoderausgabe
  blieb über die Empfangsfrist aus“:**
  - Der Android-Empfangsdekoder nahm nur Ströme bis 1280×720 an. Seit Live in
    Quellqualität läuft (Full HD, Bildschirme bis 4K), scheiterte jedes
    größere Bild schon beim Öffnen. Browser steigern ihre Auflösung, deshalb
    kam deren Bild nur kurz.
  - Neue Grenze: bis 3840×2160, soweit der Hardwaredekoder des Geräts das
    Format meldet. Eingabe bis 2 MiB wie im Raum.
  - Das erste Bild eines frisch geöffneten Dekoders darf 1 s brauchen;
    danach gilt weiter 250 ms.
- **Android: Browserbild schwarzweiß:** Fehlen die Farbangaben, gilt BT.709
  im Videobereich, wie seit B49/m24 auf Windows und macOS. Ausdrückliches HDR
  und BT.2020 bleiben schwarzweiß.
- **„Raumzeit wird abgeglichen“ / „… richtet noch Geräte ein“ trotz Ruhe:**
  - Ursache: Eine Antwort zählte nur dann als Bestätigung des Uhrenabgleichs,
    wenn sie höchstens 10 ms langsamer war als die schnellste der letzten
    2 Minuten. Im WLAN fehlt so eine Antwort leicht 15 s lang. Dann galt die
    Raumzeit als veraltet und der Teilnehmer kurz als nicht bereit.
  - Jetzt bestätigt auch eine langsamere Antwort den Abgleich, wenn ihre
    eigene Fehlergrenze (halbe Laufzeit) im 50-ms-Budget liegt und ihr Versatz
    zum Modell passt. Das Modell selbst rechnet weiter nur mit den schnellsten
    Antworten.
  - Ab 8 s Alter misst die Sitzung im Hintergrund in einer kurzen Serie nach.
    Widersprechende oder zu langsame Antworten bestätigen weiterhin nichts
    (Test `consistent_jittery_replies_…`).
- **AMBOSS-Kamera ohne Bild, bis Kamera aus/an:** Es liegt nicht am Browser.
  Kein Exklusivmodus, laut Paul. Die Windows-Aufnahme (Media Foundation und
  DirectShow für Capture-Karten) hatte außerhalb einer Aufnahme keinen
  Wächter:
  - Bleiben Bilder aus, endet die Quelle jetzt nach 4 s (vor dem ersten Bild
    nach 10 s).
  - Eine von selbst beendete Live-/Vorschauquelle wird wie „Kamera aus/an“
    automatisch neu geöffnet, höchstens dreimal pro Minute. Erst danach zeigt
    sie den Fehler.
  - In einer laufenden Aufnahme gelten unverändert die strengen Lückenregeln.
  - Bleibt das eigene Bild 6 s aus, erklärt ein Hinweis den automatischen
    Neustart.
- **Analyse:** Ein Unterticket mit gpt-6.2-astra (max) untersucht Aufnahme und
  Streaming auf allen Plattformen, einschließlich der hohen CPU- und
  Energielast unter macOS.

## Umsetzung der Astra-Analyse (TASK-0269, 02.12.; B52, m28, APK B52)

- **Fernbilder in Kachelgröße:**
  - Gemessen: Die RGB-Umrechnung eines Full-HD-Bildes kostete auf PRIDE
    26–45 ms CPU, bei 30 Bildern/s mehr als die verfügbare Zeit.
  - Bisher wurde jedes Fernbild bis 1920×1080 umgerechnet, auch für kleine
    Kacheln. Jetzt meldet die Bühne die gezeigten Kachelbreiten (Fokus groß,
    Leiste bzw. Raster klein). Jede Quelle wird höchstens in der physischen
    Größe ihrer Kachel umgerechnet. Im Füllmodus gilt eine quadratische
    Grenze, damit Hochformatquellen scharf bleiben.
  - Ein unverändertes, auch ein eingefrorenes Bild wird bei UI-Updates nicht
    mehr neu kopiert, das Slint-Bild wird wiederverwendet.
  - Die Original-Aufnahme ist davon nicht berührt.
- **Decoder bleibt bei gleichen Parametern:** Jedes Schlüsselbild legte bisher
  einen neuen Empfangsdecoder an (alle 2 s; auf Android ein frischer
  MediaCodec mit Anlaufzeit). Jetzt bleibt der Decoder, solange SPS und PPS
  gleich sind. Geänderte Parameter öffnen weiterhin einen neuen (Test
  `keyframes_with_unchanged_parameters_keep_the_decoder`).
- **Android 1440p/4K:** Auch der Ausgabepuffer des Decoders war auf 4 MiB
  begrenzt. Er ist jetzt auf 16 MiB angehoben (4K-YUV mit Ausrichtung).
- **Lobby-Zeitgeber:** Außerhalb der Lobby läuft er mit 250 statt 50 ms und
  prüft nur noch das Wiederöffnen; der Pegelmesser ruht.
- **macOS-Build im Release-Profil:** Bisher wurde der Mac im Dev-Profil gebaut
  (Core und WebRTC unoptimiert, Debug-Prüfungen aktiv). m28 nutzt wie
  Windows opt-level 3 und behält das Abwickeln bei Panik. Thin-LTO hält die
  Bauzeit auf dem MacBook Air begrenzt.
- **Bewusst offen:**
  - Native Sender beantworten keine Schlüsselbild-Anforderungen (PLI). Nach
    Paketverlust steht das eingefrorene Bild bis zum nächsten regulären
    Schlüsselbild (≤ 2 s). Das zu ändern betrifft die Encoder von Windows,
    macOS und Android.
  - Der Mac-Originalpfad startet die Kamera erst zum Take-Start. Das ist
    bewusst so und durch Tests festgelegt; eine Änderung braucht eine Prüfung
    mit echter Kamera auf PRIDE.
  - Hochformat über 2160 px (z. B. Handy-Bildschirm 1080×2400) lehnen alle
    Empfänger ab.
  - Der SPS-Farbbefund unterscheidet „fehlt“ nicht von „ausdrücklich
    HDR/BT.2020“.
## Pauls Rückmeldung vom 02.12. nachmittags (m29, APK B53)

- **Mac 88 % CPU (Windows 2,5 %), Energiewirkung > 4000:**
  - Gemessen auf PRIDE mit `ps -M`/`sample`: Der Hauptthread (Oberfläche)
    hatte 44 min CPU in gut 90 min Laufzeit.
  - Slint zeichnete auf dem Mac mit dem Softwarerenderer. Dort entfällt das
    Teilneuzeichnen, deshalb wurde für jedes Videobild das ganze
    Retina-Fenster (≈ 2800 × 1800 Pixel) auf der CPU gezeichnet.
  - Ab m29 nutzt der Mac Skia (Metal/GPU), ohne neue Pakete im Lockfile.
    Windows und Android bleiben beim Softwarerenderer.
  - Die höhere Latenz des nativen Mac-Bildes gegenüber dem Browser hat sehr
    wahrscheinlich dieselbe Ursache: Der Hauptthread ist mit dem Zeichnen
    ausgelastet, also erscheinen die Bilder verspätet.
- **Android zeigt das Mac-Bild nicht:**
  - VideoToolbox schreibt in die SPS keine VUI-`bitstream_restriction`. Der
    Android-Decoder hält deshalb Bilder für eine mögliche Umsortierung
    zurück, bis die Empfangsfrist abläuft.
  - Die Edge-SPS nennt `max_num_reorder_frames = 0` und
    `max_dec_frame_buffering = 1`, deshalb kamen Browserbilder an.
  - Die SPS-Ergänzung, die es seit 27.11. für Windows gibt
    (`video_display_sps.rs`), gilt jetzt auch für den Android-Decoderstart.
- **Android-Aufnahme (TASK-0270, Emulator, B52):** Das Audio-Original
  funktioniert: vollständiges WAV, die PCM-Prüfsummen auf Android und Host
  stimmen überein. Video scheiterte an drei Stellen:
  - **Logische Mehrfachkameras:** Sie wurden grundsätzlich abgelehnt („Per-frame
    physical camera orientation required“). Die Haupt-Rück- und oft auch die
    Frontkamera heutiger Handys sind solche Kameras, deshalb gab es weder
    eigenes Bild noch Kamera-Original (APK B54). Zugelassen sind sie jetzt,
    wenn alle physischen Kameras dahinter dieselbe `SENSOR_ORIENTATION` melden
    wie die logische; ein Wechsel zwischen ihnen kann das Bild dann nicht
    drehen. Ist eine unlesbar oder abweichend, wird weiter abgelehnt.
    Vertragstest `CameraOrientationTest` erweitert; seine veraltete Erwartung
    zu UHD-Vierteldrehungen (seit B43 zulässig) ist korrigiert.
  - **1080p:** Der Software-Encoder des Emulators lehnte Baseline bei
    1080×1920/20 Mbit/s ab. Weil die Take-Vorbereitung gemeinsam abbricht,
    endete damit auch Audio. Auf Hardware-Encodern echter Geräte ist das
    unbelegt; bleibt offen.
  - **Zeitbasis:** Die virtuelle Rückkamera lag 27,8 ms vor der Systemzeit
    (Toleranz 5 ms) bzw. hatte keine REALTIME-Zeitbasis. Das ist eine
    Emulator-Eigenheit; die Toleranz bleibt.
## Abend 02.12.: Mac-CPU und Latenz gemessen (B55/B56, m30–m32)

Gemessen im echten Raum „Testraum123“ (AMBOSS, PRIDE, Browser). Beide
Clients wurden per UI Automation bzw. AX gesteuert; Paul hatte das erlaubt.

| Stand (Mac im Raum, 2 Fernkameras) | CPU gesamt | UI-Thread |
| --- | ---: | ---: |
| m28 (Softwarerenderer) | 88 % | ~50 % |
| m29 (Skia/Metal) | 79 % | ~50 % |
| m30 (30-Hz-Takt, keine Gesten-Reaktionen) | 62 % | ~33 % |
| m31/m32 (RGBA statt RGB) | 49 % | ~11 % |

- **Ursache des Rest-UI-Threads in m30:** Gemessen mit symbolisiertem
  Zwillingsbuild und `sample`: 63 % der UI-Thread-Proben lagen in Slints
  Skia-Bild-Upload (`cached_image::as_skia_image`). Skia kennt kein 24-Bit-RGB,
  deshalb erweiterte Slint jedes Bild Byte für Byte per Iterator. Unter
  macOS/iOS bekommt Slint jetzt RGBA aus einer engen Schleife (`rgb_image`).
- **Latenz:** Die Kacheln tragen eine Verzögerungsdiagnose, nur für
  Bedienhilfen bzw. Automatisierung lesbar. Sie misst die Zeit von der
  Senderuhr (RTCP-NTP) bis jetzt, davon den lokalen Anteil und den
  Lippensynchron-Halt.
  - Windows → Mac: 587 ms gesamt, davon 417 ms lokal, Halt 0 ms.
  - Browser → Mac: 19 ms lokal.
  - Ursache: VideoToolbox hielt Windows-Bilder zurück, weil
    Media-Foundation-Live-Streams keine `bitstream_restriction` tragen. Ab
    m32 bekommt auch VideoToolbox die SPS-Ergänzung, danach Windows → Mac
    191–224 ms gesamt, davon 12–46 ms lokal.
  - Die Gesamtwerte hängen an den Systemuhren: AMBOSS +73 ms gegen
    time.windows.com, PRIDE ±0,3 ms. Die NTP-Zeit des Browsers ist keine
    Systemzeit, deshalb zeigt dessen Gesamtwert gleichbleibend etwa 1 s.
- **Offen:** Der verbleibende Sender- und Netzanteil (Capture-Karte,
  MF-Encoder) und die Antwort auf Schlüsselbild-Anforderungen.

## Nacht 02./03.12.: Ruckeln am Sender, Mac-Empfang (TASK-0271, TASK-0272)

Paul: Das Windows-Bild ruckelt auf dem Mac deutlich mehr als das
Browserbild, und die Latenz ist schlechter. Zwei Teilaufgaben (GPT-6.2-Sol)
haben gemessen und umgesetzt; TASK-0218 hat zusammengeführt.

- **Ursache des Ruckelns: der Sender.** Alle nativen Clients sendeten die
  Kamera mit 15 Bildern/s, der Browser mit 30. Dazu wartete jedes Livebild
  vor dem Encodieren auf das folgende, nur um seine genaue Dauer zu kennen:
  67 ms zusätzliche Latenz. Jetzt senden Kameras mit 30 Bildern/s und jedes
  Bild wird sofort encodiert (`live_camera.rs`). Die Encoder verlangen eine
  lückenlose Zeitachse; die Liveschleife führt deshalb eine eigene (jedes
  Bild dauert so lange wie das Intervall davor) und veröffentlicht jedes
  Paket zu seiner Aufnahmezeit. Bildschirmfreigaben bleiben bei 15 Bildern/s
  (allein die 4K-Farbumrechnung dauert ~74 ms).
- **Empfang auf dem Mac (TASK-0271):** Im direkten Vergleich desselben Bildes
  war die native App schon vorher etwa gleichauf mit Brave und danach im
  Median 12,6 ms schneller. Lokaler Anteil p50 29,2 → 18,7 ms. Behoben: Ein
  kurz belegter Mutex beim Einreihen eines H.264-Bildes galt als Paketverlust
  und erzwang ein Schlüsselbild; NV12 wird ohne Kopie gelesen; UI-Updates
  pro Fenster gebündelt, der 30-Hz-Takt hält seine Phase.
- **Mac-CPU (TASK-0272):** Farbumrechnung und Boxfilter mit NEON, RGBA ohne
  doppelte Initialisierung. Raum 50,3 → 48,2 %, Lobby 48,3 → 43,5 %. Das
  Ziel „deutlich weniger“ ist damit nicht erreicht; mit 30 Bildern/s je
  Kamera verdoppelt sich zudem die Umrechnung pro Fernkamera. Nächster
  Schritt: Umrechnung und Skalierung in VideoToolbox statt auf der CPU.
- **Android:** Der Live-Encoder des Pixel 8 stieg nach dem Kamerawechsel aus,
  ohne Grund in der Meldung. Die Meldung nennt jetzt den Encoderfehler.
- **Android, Ursache (03.12., B59):** Javas `VideoEncoder.openLive` ließ nur das
  alte feste Liveprofil zu (höchstens 640×360, genau 15 Bilder/s, genau
  750 kbit/s). Seit Live der Verbindung folgt, scheiterte jeder neu erzeugte
  Encoder („kurz ein Bild, dann weg“), mit 30 Bildern/s schon der erste. Die
  Grenzen folgen jetzt den Livestufen, das Level-Hinweis passt zu Größe und
  Rate, und die Meldung enthält den Text der Java-Ausnahme.
- **Mac-CPU, Abschluss TASK-0272:** Ein GPU-Pfad (NV12 über IOSurface als
  WGPU/Metal-Textur, bytegleich zur CPU-Umrechnung) war im Raum schlechter als
  der CPU-Pfad: 54,6/59,5 % gegen 45,7/47,5 %, mehr Wakeups, mehr Last im
  Sitzungsthread. In der Lobby brachte Metal 43,0 → 42,15 %. Beides ist nicht
  übernommen (Branch `task218-maccpu`, e3e2126, bleibt als Referenz). Mit 30
  Bildern/s je Fernkamera liegt der Mac im Raum bei etwa 46–50 % – also
  doppelte Bildrate bei gleicher Last wie m32 mit 15 Bildern/s.

## Abend 03.12.: Live-Audio-Latenz (B60, m34)

Paul fragte, ob die Live-Latenz vor allem beim Ton gut optimiert ist. Sie war
nie gemessen worden. Der Weg Mikrofon → Lautsprecher im Code (vor B60):

| Stufe | Windows | macOS | Android |
|---|---|---|---|
| Aufnahme | ~10 ms (WASAPI-Periode) | 20 ms Puffer + bis 10 ms Abfrage | ~20 ms, AAudio ohne Low-Latency |
| Opus 20-ms-Rahmen + Lookahead | 26,5 ms | 26,5 ms | 26,5 ms |
| Jitterpuffer | 40–120 ms | 40–120 ms | 40–120 ms |
| Ausgabe | 100 ms, immer voll | 3 × 20 ms + 10-ms-Abfrage | 20–40 ms |

Geändert in 8b3657f:
- Windows-Ausgabe nur bis 30 ms (mindestens drei Geräteperioden) füllen.
- macOS/iOS-Ausgabe 3 × 13,3 ms; der AudioQueue-Callback weckt den Worker.
- Sendetakt: Ein Paket wird höchstens 4 ms zurückgehalten. Vorher wuchs die
  Zurückhaltung bei einer etwas schnelleren Mikrofonuhr unbegrenzt (Millisekunden
  pro Minute, bis der 200-ms-Ring überlief).
- Jitterpuffer: Untergrenze nach Aussetzern sinkt alle 4 s (statt 10 s),
  Ratenkorrektur bis 0,2 % (statt 0,1 %).
- Diagnose: Kamerakacheln tragen zusätzlich „Ton X ms“ (Senderuhr bis
  Ausgabe-Lesekopf desselben Teilnehmers, ohne Gerätelatenz danach).

Messung 04.12. (Windows B60 → Mac m35, 27 Werte, AMBOSS-Uhr per w32tm um
317 ms korrigiert, PRIDE ±4 ms): Bild ~63 ms gesamt (lokal 30 ms; vorher
~120–150 ms), Ton ~136 ms bis zum Lesekopf der Mac-Ausgabe (Streuung ±11 ms,
ohne Gerätelatenz danach). Der Ton liegt damit ~70 ms hinter dem Bild; der
Mac hat keine Geräteuhr und deshalb keinen Lippensynchron-Halt. Grob
aufgeteilt: Aufnahme ~10, Opus-Rahmen + Lookahead 26,5, Senden/Netz ~5–10,
Mac-Ausgabe ~27, Rest ~60–70 ms Jitterpuffer. m35 meldet dafür die
Ausgabe-Leseposition aus den AudioQueue-Rückgaben (e60fc11).

Offen: Jitterpuffer (Untergrenze 40 ms + 4 × Jitter) nur mit Hörtest
verkleinern, AAudio-Aufnahme im Low-Latency-Modus, Opus „Low Delay“,
Stille-Vorlauf beim Start.
## Ursache der stockenden Slint-Bedienung

Gemessen mit `apps/native/examples/ui_perf_probe.rs`: tatsächliches Winit-Fenster,
kompilierte Studio-Oberfläche und produktive Render-Anbindung
(`render`, `video_display_ui`), synthetischer Viererraum mit drei Fernkameras,
40 Chatzeilen und vier gespeicherten Räumen, 1100 × 820 logische Pixel,
Skalierung 1,0, ENVY. Jeder Wert ist die Zeit bis zum fertig gerenderten
Gesamtbild (`take_snapshot`, Softwarerenderer).

| Gleicher Ablauf                | Vorher: alte UI, Buildprofil von B11 | Alte UI, nur Slint optimiert | Nachher: neue UI, neues Profil |
| ------------------------------ | ------------------------------------ | ---------------------------- | ------------------------------ |
| Vollbild neu zeichnen          | 132,9 ms (Median) / 139,4 ms (P90)   | 18,7 / 19,7 ms               | 21,5 / 26,3 ms                 |
| Neues Bild je Fernkamera       | 134,3 / 138,2 ms                     | 20,0 / 21,5 ms               | 21,1 / 26,4 ms                 |
| Scrollschritt der langen Seite | 133,7 / 143,1 ms                     | 20,1 / 23,4 ms               | 20,3 / 23,2 ms (Einrichtung)   |

**Hauptursache:** Die normalen Windows-Kandidaten werden im `dev`-Profil gebaut;
nur `localtake-native` erhielt `opt-level=3`. Slints Softwarerenderer,
Textsatz und Fensterkopie liefen dadurch unoptimiert: rund 130 ms je Bild,
also etwa 7 Bilder/s beim Scrollen und bei jedem Kamerabild. Allein die
Optimierung dieser reinen Rust-Abhängigkeiten senkt denselben Ablauf mit
unveränderter alter Oberfläche auf rund 20 ms. Die Werkzeugkette behält
Debug-Assertions im eigenen Code. Behebung: `[profile.dev.package]` im
Workspace-`Cargo.toml` optimiert Slint-, Text-, PNG/JPEG- und
`softbuffer`-Crates; C-Abhängigkeiten werden nicht neu gebaut.

**Zweite Ursache:** Jedes empfangene Kamerabild (bis 10/s je Quelle) und jeder
Raumzustand ersetzte das ganze Slint-Modell. Dadurch wurden alle Kacheln bzw.
gespeicherten Räume neu erzeugt und die lange Seite neu gelayoutet. Jetzt werden
Zeilen bei gleicher Teilnehmerfolge an Ort und Stelle aktualisiert; gespeicherte
Räume nur bei Änderung. Bildpuffer und Beschriftungslogik bleiben unverändert.
Das Gesamtbild-Messverfahren zeigt diesen Anteil nicht, weil es immer das
ganze Fenster zeichnet; im echten Fenster begrenzt er Layout und Neuzeichnen auf
die betroffenen Kacheln.

Die neue Oberfläche allein ist nicht schneller zu zeichnen als die alte bei
gleichem Profil; sie entlastet durch kürzere Seiten, eine nicht scrollende Bühne
und nur sichtbare Seiten. Rohwerte: `work/task218-perf/before-b11.json`,
`before-b11profile.json`, `before-slintopt.json`, `after-normal.json`.
Ausgangsquellen und Ausgangsbinärdatei: `work/task218-before/manifest.json`.

## Prüfungen

Alle auf ENVY, Toolchain und Buildparameter wie beim normalen Windows-Kandidaten
(`--config profile.dev.package.localtake-native.opt-level=3`).

- Nativer UI-Smoke `ui_smoke` (tatsächliches Winit-/Softwarefenster, produktive
  Callbacks): bestanden. Raum-/Ablage-/Quellencallbacks, eingefrorene
  Livefreigaben, Pause offline/beschäftigt, Vorschau- und Videobrücken mit
  erhaltenen Bildpuffern, Export- und Web-Archiv-Callbacks, breite/schmale
  Aufnahmen und Inline-Info mit Android-Zurück. Das Beispiel war vor dieser
  Arbeit nicht mehr baubar: geänderte Farb-API und Stop über den gemeinsamen
  Raumtake. Beides wurde an die bestehende Kernsemantik angepasst; keine
  Produktlogik wurde dafür geändert.
- `room_controls_tests` (Softwarefenster, echte Zeiger-/Tastatureingabe): 4/4.
  Aufnehmen/Trennen erreichbar von 256 bis 860 px; Aufnehmen/Stoppen folgt dem
  Take-Zustand; Trennen bricht Verbindungsaufbau ab; Neu verbinden;
  Qualitätswahl nur für den Host; Host-Stop nach lokalem Recorderfehler mit
  aktueller Take-ID.
- Betroffene native Tests `room_controls`, `video_display` und `preview` mit
  dem Endstand: 106 bestanden, 0 fehlgeschlagen, 6 ausdrücklich gestartete
  Integrationsläufe ignoriert (`work/task218-perf/test-final.txt`).
- Web: `npm run typecheck:client` ohne Fehler; Vitest
  `screen-export-preview`, `diagnostics`, `clock`: 23/23. Browser-Smoke
  `node scripts/studio-smoke.mjs http://localhost:43171/ transfer` mit Edge
  157: Raum erstellen/beitreten, Hostqualität, Kanäle, gemeinsame Aufnahme,
  Stop, Gast-Neuladen während der Übertragung, fortgesetzte und vollständige
  Bestände; Eigenes-Bild-Kachel 16:9. Bilder: `work/studio-smoke.png`, vorher
  `work/task218-before/studio-smoke-previous.png`.
- Ansichtsbelege nativ: `work/task218-perf/final/` (Raster, Fokus,
  Einrichtung, Aufnahmen, Einstieg; jeweils breit und 390 px Telefonbreite).

Rustfmt auf allen geänderten Rust-Dateien ohne Abweichung; Prettier auf
`StudioView.vue`.

## Installation auf AMBOSS und PRIDE

Auf Nutzerauftrag vom 17.11.2026 (TASK-0218, „installieren und starten“).

- **Windows B12** (ENVY-Build, gleicher Befehl und gleiche Umgebung wie B11, mit
  neuem Workspace-Profil): 47.997.440 Byte, SHA-256
  `29d7ca693b6ef426c9f031ab4009652ce369867c13aa7e0a147adefb49db3c03`, Beleg
  `work/task218-windows-b12/build.json`. Auf AMBOSS nach
  `%LOCALAPPDATA%\Programs\LocalTake\releases\2026-11-17-b12-ui` installiert und
  hashgeprüft. Der Startmenüeintrag „LocalTake“ zeigt jetzt auf B12; B11 bleibt
  daneben erhalten. Gestartet über den Startmenüeintrag mit dem normalen Profil
  (Sitzung 1). Das Fenster „LocalTake · Native“ ist sichtbar und nicht
  minimiert. Eine DPI-gerechte Fensteraufnahme (144 DPI) zeigt die neue
  Oberfläche mit Studio/Einrichtung/Aufnahmen, „Raum öffnen“, „Vor dem
  Raumöffnen“ und „Gespeicherte Räume“
  (`work/task218-install/amboss-start-check-dpi.png`). Die App läuft weiter.
  Es lief vorher keine LocalTake-Instanz; nichts wurde beendet.
- **Windows B13** (UI-Runde 2, 18.11.): 50.923.520 Byte, SHA-256
  `e9bf1130dca7446df1ae8fcd38fd2afef156bd5cf928b42c65b5e381e5721c27`, auf AMBOSS
  installiert und gestartet (`work/task218-install/amboss-b13-start.png`).
- **Windows B14** (UI-Runde 3, 19.11.): 51.164.672 Byte, SHA-256
  `59f31109f74a70af182a68b1e68b02891d6ac5c1e82e0a1e093f8302ddc1c560`
  (`work/task218-windows-b14/build.json`). Unter
  `releases\2026-11-19-b14-ui` installiert; der Startmenüeintrag zeigt auf B14,
  B11 bis B13 bleiben erhalten. Über den Startmenüeintrag gestartet
  (Sitzung 1, Fenster sichtbar). Die Aufnahme zeigt die automatisch gelesenen
  echten Geräte (Kamera „AVerMedia HD Capture“, Mikrofon „Shure MV6“) und
  Pauls gespeicherte Räume (`work/task218-install/amboss-b14-start.png`).
  Vor B13 und B14 lief jeweils keine LocalTake-Instanz; nichts wurde
  beendet.
- **macOS**: Quellstand B14 (UI-Runde 3) am 19.11. nach PRIDE übertragen und hashgeprüft; der Build `evidence/task218-ui-m3` wurde dort gestartet. Seitdem ist PRIDEs AgentManager nicht erreichbar („Provider connection is closed“, zuletzt geprüft am 22.11.). Buildergebnis, Installation und Start auf PRIDE sind deshalb **nicht** belegt. `~/Applications/LocalTake.app` ist unverändert Mac490. Das Installationsskript `work/task218-mac-install.py` (bzw. `incoming-task218-m3/task218-mac-install-m3.py` auf PRIDE) behält den bisherigen Bundle und prüft Signatur und sichtbares Fenster.

## Grenzen

- Messungen auf ENVY im synthetischen Raum; keine Messung auf AMBOSS, PRIDE
  (macOS) oder Android-Gerät. Android nutzt ebenfalls den Softwarerenderer und
  profitiert vom Profil nur, wenn sein Build das `dev`-Profil verwendet.
- Eine Ereignisschleifen-Messung mit Teilaktualisierung war auf ENVY nicht
  aussagekräftig: auch der alte Stand zeigte dort 60 Timerticks/s, das
  verborgene Fenster wurde also nicht tatsächlich neu gezeichnet. Diese Werte
  werden nicht als Beleg verwendet.
- Keine neuen Installationen, Kandidaten-Builds, Rollouts, Commits oder
  physischen Geräte-/Sensorprüfungen. Die installierten Stände B11 (AMBOSS) und
  Mac490 (PRIDE) enthalten diese Oberfläche noch nicht.
- Web-Fokus mit mindestens zwei Fernquellen ist typgeprüft, aber im Browser
  nicht gezeigt; der Browser-Smoke hat einen Gast und prüft Raster und eigenes
  Bild. Die Ansicht wechselt nur Klassen, Videoelemente bleiben montiert.
- Die native Bühne zeigt Kacheln für empfangene Kamera-/Bildschirmbilder;
  Teilnehmende ohne Bild stehen in „Teilnehmer und Chat“.
- iOS-spezifische Bereiche (Dokument-App, iOS-Kameras/-Eingänge) wurden nur
  übernommen und kompiliert, nicht auf iOS gezeigt (gemäß 858 zurückgestellt).
