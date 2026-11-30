# LocalTake – Design-Review Web und Slint gegen Riverside (TASK-0237)

Stand 22.11.2026. Reines Review für die Umsetzung in TASK-0218; kein Produktcode
wurde geändert. Geprüft wurden der Web-Client (`apps/client/src/studio/`) und die
native Slint-Oberfläche B14 (`apps/native/ui/`) gegen die aktuelle offizielle
Riverside-Oberfläche. Zeilenangaben beziehen sich auf den Arbeitsstand dieses
Tages.

## 1. Ergebnis in Kürze

Die Slint-Oberfläche B14 sieht Riverside inzwischen ähnlich, bedient sich aber
nicht so. Der Web-Client ist weiterhin ein anderes Produkt: hell, mit dauerhaft
sichtbarer Einrichtungs-Seitenleiste, ohne Lobby. Pauls dritter Hinweis
(„Mikrofon und Kamera nicht gefunden“) ist in beiden Oberflächen noch offen.

Die sechs Punkte mit der größten Wirkung:

1. **Geräte gehören an die Knöpfe.** Riverside öffnet Mikrofon-, Lautsprecher-
   und Kamerawahl über einen kleinen Pfeil direkt an „Audio“ und „Video“ in der
   Steuerleiste. In Slint führt der Knopf „Geräte“ im Raum auf eine Seite, auf
   der alles gesperrt ist. Im Web steckt die Wahl in der Seitenleiste, auf dem
   Telefon hinter einem unbeschrifteten Symbol. → M2
2. **Im Raum darf nichts tot sein.** Wer nativ ohne Freigaben beitritt, sieht
   drei graue, nicht anklickbare Knöpfe und drei Zeilen Fachtext. → M4
3. **Die Lobby braucht eine Reihenfolge.** Heute: zwei konkurrierende Spalten,
   eine leere Vorschaufläche, Status-Chips in interner Sprache, „wählen“ und
   danach „Verwenden“. Riverside: eine Karte, Name → Kamera → Lautsprecher →
   Mikrofon → Beitreten. → M3
4. **Eine Steuerleiste nach einem Muster.** Gleiche Reihenfolge, gleiche Form,
   „Verlassen“ rechts außen, „Ansicht“ in der Leiste statt schwebend über dem
   Bild. → M5
5. **Web und Slint auf ein Gerüst und ein Vokabular.** Lobby → Studio →
   Aufnahmen, dunkel, gleiche Begriffe. Heute heißt dasselbe „Trennen“ und
   „Raum verlassen“, „Originalablage“ und „Aufnahmeordner“. → M1, M8
6. **Status in einer Zeile, Übertragung als ruhiger Zustand.** Fachtexte unter
   der Bühne und drei Balken plus Dialog im Web weichen einer Statuszeile, einer
   Kopfzeilen-Pille und einer Karte mit Personenliste. Bestätigte Zustände,
   Teilbestände und Fehler bleiben dabei immer sichtbar. → M6, M7

Nicht übernommen werden darf von Riverside alles, was LocalTakes Freigaben und
Belege aufweichen würde: automatische Gerätewahl, frei nachholbare Freigaben im
Raum, eine optimistische „Uploaded“-Meldung und das Ausblenden des
Aufnahmestatus (Abschnitt 10).

## 2. Grundlage und Grenzen

### Riverside (abgerufen am 22.11.2026)

`support.riverside.com` war diesmal erreichbar: sowohl die HTML-Seiten (mit
Browser-Kennung, nach Weiterleitung) als auch die öffentliche Help-Center-API
(`/api/v2/help_center/en-us/articles.json`, 1005 Artikel). Gelesen wurden die
Artikeltexte aus der API. Von den eingebetteten offiziellen Screenshots und GIFs
wurden 27 heruntergeladen und die unten genannten gesichtet (bei GIFs
Einzelbilder).
Zusätzlich das offizielle Tour-Video auf `riverside.com` über sein Transkript.

| Thema                       | Quelle (Bearbeitungsstand laut API)                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| --------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Lobby, Gerätewahl           | [Select your camera, speakers, and mic in the lobby](https://support.riverside.com/hc/en-us/articles/5803232647965) (12.11.2026) · [Join a studio as a guest](https://support.riverside.com/hc/en-us/articles/5252042203037) (27.08.2026) · [Check your framing and lighting in the studio lobby](https://support.riverside.com/hc/en-us/articles/38830721875229) (03.09.2026)                                                                                                                                                                                             |
| Neues Studio                | [What's changed in the studio?](https://support.riverside.com/hc/en-us/articles/36653757939485) (01.07.2026) · [A tour of the Riverside studio](https://riverside.com/university-videos/new-riverside-studio) (Video vom 28.06.2026, Transkript)                                                                                                                                                                                                                                                                                                                           |
| Geräte im Studio            | [Change camera input](https://support.riverside.com/hc/en-us/articles/5287888159261) · [Change microphone input](https://support.riverside.com/hc/en-us/articles/5287930320669) · [Change audio output device](https://support.riverside.com/hc/en-us/articles/12187323736477) (alle 06.11.2026)                                                                                                                                                                                                                                                                           |
| Layouts, Ansicht            | [Change your layout (hosts)](https://support.riverside.com/hc/en-us/articles/22596801513373) (09.11.2026) · [Change your layout (guests)](https://support.riverside.com/hc/en-us/articles/36659462458397) (08.10.2026) · [Use Focus view](https://support.riverside.com/hc/en-us/articles/40587652890269) (12.11.2026) · [Picture-in-picture mode](https://support.riverside.com/hc/en-us/articles/25825593289885) (18.10.2026)                                                                                                                                            |
| Seitenleiste, Einstellungen | [Studio sidebar: Overview](https://support.riverside.com/hc/en-us/articles/5287360943261) (17.11.2026) · [Access studio settings](https://support.riverside.com/hc/en-us/articles/5271888353565) (30.10.2026)                                                                                                                                                                                                                                                                                                                                                              |
| Einladen                    | [Invite participants to record in your studio](https://support.riverside.com/hc/en-us/articles/5252390112413) (19.10.2026)                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| Aufnahme, Stop, Verlassen   | [Start and stop a recording](https://support.riverside.com/hc/en-us/articles/5286767295133) (08.11.2026) · [Leave the studio](https://support.riverside.com/hc/en-us/articles/13215082713757) (11.11.2026) · [What happens if I get disconnected](https://support.riverside.com/hc/en-us/articles/10007686668061) (27.08.2026)                                                                                                                                                                                                                                             |
| Upload-Status               | [Has my recording finished uploading?](https://support.riverside.com/hc/en-us/articles/5460933431453) (11.11.2026) · [Confirm participants' tracks are uploading](https://support.riverside.com/hc/en-us/articles/5287442440093) · [Recordings status guide](https://support.riverside.com/hc/en-us/articles/5457425335965) · [What is a partial high quality track?](https://support.riverside.com/hc/en-us/articles/19508681766557) (alle 27.08.2026) · [Upload progress on the mobile app](https://support.riverside.com/hc/en-us/articles/10055420685597) (11.11.2026) |
| Weiteres                    | [Share your screen](https://support.riverside.com/hc/en-us/articles/5450225919773) (24.09.2026) · [Studio hotkeys](https://support.riverside.com/hc/en-us/articles/13239033841949) (06.10.2026) · [Mute or unmute a participant's microphone](https://support.riverside.com/hc/en-us/articles/12248476965789) (27.08.2026)                                                                                                                                                                                                                                                 |

Gesichtete offizielle Bilder liegen verkleinert und unversioniert unter
`work/task237-design-review/riverside/view/<Anhang-ID>.jpg`, bei GIFs als
`<Anhang-ID>-f<Bildnummer>.jpg` (Original:
`https://support.riverside.com/hc/article_attachments/<Anhang-ID>`). Die
Artikeltexte liegen als API-Antworten unter `…/riverside/list/`. Sie dienen
nur dem Vergleich; nichts davon wurde in LocalTake übernommen. Im Text als
**R-Bild** mit Anhang-ID zitiert:

| R-Bild                         | Zeigt                                                    |
| ------------------------------ | -------------------------------------------------------- |
| 40617416247581, 36563919980061 | Lobby (Host und Gast)                                    |
| 36629835443229                 | Studio mit geöffnetem Video-Menü                         |
| 36567093918237                 | Studio mit geöffnetem Audio-Menü (GIF)                   |
| 36679678603037                 | Layout-Streifen über der Steuerleiste                    |
| 40606448782365                 | Focus view (GIF)                                         |
| 36629687368093                 | Aufnahmestart mit Countdown, „Stop“ und „Mark“ (GIF)     |
| 36678945114141, 36678966062237 | Upload-Status nach dem Stoppen                           |
| 36761674607645                 | Upload-Status mit mehreren Personen und Bildschirmspuren |
| 38688793764509                 | People-Panel mit Personenmenü                            |
| 36562914097821                 | Quick settings                                           |
| 36560051783709                 | „Invite people“ (GIF)                                    |
| 36678582879005                 | Seite nach dem Verlassen mit „Rejoin studio“             |
| 36678966062365, 36678945116189 | Mobile App: Upload-Leiste und -Blatt                     |
| 28759148674205                 | Mobile App: Aufnahmebildschirm                           |

**Grenzen:** Kein Riverside-Konto, also keine eigene Bedienung. Hover-Verhalten,
Animationen und Zeitabläufe sind nur aus Hilfetexten und GIF-Einzelbildern
abgeleitet. Die Mobile-App und die Mac-App sind nur über Hilfe-Screenshots
belegt. Das Video wurde nicht abgespielt, nur sein Transkript gelesen. Ältere
Bilder der Seitenleiste (2024) wurden nicht verwendet.

### LocalTake

- **Slint B14**, tatsächliches Fenster mit synthetischem Viererraum, heute neu
  erzeugt mit der vorhandenen `ui_perf_probe.exe` (Quellen seit dem Build vom
  19.11. unverändert): `work/task237-design-review/slint/b14-*.png`. Alle
  Ansichten ohne Testbild sind bytegleich mit `work/task218-perf/v4/`. Im Text
  **S-Bild**. Zeiten der neuen Messung: Vollbild 26,7 ms Median, Scrollschritt
  26,6 ms, Einstellungen 21,8 ms – kein Rückfall in die 130-ms-Klasse aus
  `docs/ui-review.md`.
- **Echtes AMBOSS-Fenster B14:** `work/task218-install/amboss-b14-start.png`
  (**A-Bild**).
- **Web**, heute neu aufgenommen: 26 Bilder unter
  `work/task237-design-review/web/` (**W-Bild**), Edge 158 headless gegen den
  lokalen Dev-Client, zwei Browser (Host und Gast), synthetische Quellen und
  Testablage. Zustände: Ordnerdialog, vor dem Raum, Einladen, Gast-Einladung,
  Raum zu zweit, Aufnahme, Übertragung, Abschluss, Aufnahmen; jeweils 1440 px,
  teils 1024 px, 390 px und dunkel. Skript:
  `work/task237-design-review/tools/web-shots.mjs`.

**Grenzen:** Nur synthetische Quellen, keine echten Kameras oder Mikrofone. Die
Slint-Probe zeigt den Raum ohne gewählte Quellen und keine laufende Aufnahme;
diese Zustände sind aus dem Code beurteilt. macOS, Android und iOS wurden nicht
gezeigt (PRIDE nicht erreichbar). Die Web-Bilder stammen vom Dev-Server und
enthalten Entwicklerelemente („Verbindungsdiagnose“, „Diagnose“ im
Seitenleistenfuß, „Temporäre Testablage“), die im Produktionsbuild fehlen und
hier nicht bewertet sind.

## 3. Was Riverside ausmacht

Acht Prinzipien, auf die sich die Befunde beziehen:

- **R1 · Eine Lobby-Karte.** Links groß die Vorschau mit dem Vermerk „1080p /
  25fps – This is how you'll be recorded“, rechts „Let's check your devices“:
  Name, Kamera, Lautsprecher mit „Test“, Mikrofon mit „Test“ und Pegel,
  „Using headphones? Yes/No“, ein Hauptknopf „Join studio“. Sonst nichts
  (R-Bild 40617416247581).
- **R2 · Die Bühne füllt den Bildschirm.** Kopfzeile nur mit Name der Aufnahme
  und rechts dem Upload-Status. Auf den Kacheln nur der Name unten links und
  ein Pegelsymbol.
- **R3 · Eine zentrierte Steuerleiste, ein Muster.** Symbol über kurzer
  Beschriftung: Record (rot gefüllt) · Audio · Video · Share · React · Script ·
  Layout · Leave (rotes Symbol, ganz rechts). Stumm und Kamera aus erscheinen
  rot und durchgestrichen (R-Bild 36678966062237).
- **R4 · Geräte am Knopf.** Der Pfeil oben rechts an „Audio“ öffnet Mikrofon
  (Liste mit Häkchen, Pegel, „Can't see my mic“), Lautsprecher, Echo
  Cancellation und „Audio settings“; an „Video“ die Kameraliste, „Mirror my
  video“ und „Video settings“ (R-Bilder 36567093918237, 36629835443229).
  Während der Aufnahme lässt sich das Eingabegerät nicht wechseln.
- **R5 · Seltenes in die rechte Leiste.** People, Chat, Settings als Symbole
  mit Beschriftung am rechten Rand; ein Klick öffnet ein Panel, die Bühne
  bleibt sichtbar. „Quick settings“ zeigt fünf Zeilen und „Open all settings“
  (R-Bild 36562914097821).
- **R6 · Ansicht ist persönlich und schnell.** „Layout“ zeigt einen Streifen
  mit Miniaturen; jede Kachel lässt sich anpinnen; „Focus view“ blendet beim
  Aufnehmen die Bedienelemente aus und verkleinert das eigene Bild.
- **R7 · Nach dem Stoppen ein ruhiger Upload-Zustand.** Karte unten in der Mitte
  mit einer Zeile je Person und Spur, oben rechts „✓ Uploaded“. Mobil eine
  Leiste oben: „Uploading recording… Stay here until the upload is done.“
- **R8 · Einladen aus dem People-Panel.** „Invite via link or email“ öffnet
  einen Dialog mit Link, Rolle und „Copy link“.

## 4. Pauls Hinweise und die Ziele aus TASK-0218

| Aussage                                                                                                 | Stand heute                                                                                                                                                      | Befunde                          |
| ------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------- |
| **Hinweis 1** · massiv verbessern, vereinfachen, angleichen                                             | Slint und Web folgen zwei verschiedenen Aufbauten und Wortschätzen.                                                                                              | M1, M5, M8                       |
| Hinweis 1 · eher wie Riverside Studio                                                                   | Slint optisch nah, Bedienlogik nicht; Web weit entfernt.                                                                                                         | M1–M7, Abschnitt 5               |
| Hinweis 1 · Slint unbenutzbar, Scrollen laggt                                                           | Ursache behoben und gemessen (`docs/ui-review.md`); heute 26,7 ms je Vollbild. Im Studio wird nicht gescrollt; Lobby, Einstellungen und Aufnahmen scrollen noch. | M3, S3, S8                       |
| Hinweis 1 · der Dialog passt nicht zum Anwendungsfall                                                   | Web: nicht schließbarer Ordnerdialog über abgedunkeltem Studio, für Gäste zwei Dialoge nacheinander; Übertragungsdialog über dem Studio.                         | M3, M7                           |
| Hinweis 1 · nur gerade gebrauchte Bedienelemente, Seltenes in Menüs                                     | Slint: Kopfzeile mit sieben Einträgen, drei bis vier Textzeilen unter der Bühne. Web: Seitenleiste dauerhaft, Feinregler unter der Steuerleiste.                 | M5, M6, S2, S3, S11, Abschnitt 9 |
| Hinweis 1 · Ansicht umschaltbar (eigenes Bild klein, Fokus)                                             | Vorhanden in beiden (Raster, Fokus, Eigenes Bild). Position und Auffindbarkeit schwach.                                                                          | M5, S6, K1, K2                   |
| **Hinweis 2** · Icons fehlen                                                                            | Slint hat Lucide-Icons. Web-Leiste ohne Beschriftung, Kamera als Fotoapparat, „Verlassen“ fehlt in der Leiste; Slint nutzt einen Telefonhörer.                   | M5, S5                           |
| Hinweis 2 · gute Positionierung                                                                         | Lobby zweispaltig ohne Reihenfolge; Ansicht verdeckt Kacheln; „Trennen“ gleichgewichtig neben „Aufnehmen“.                                                       | M3, M5, S2                       |
| Hinweis 2 · Ausblenden von nicht immer Gebrauchtem                                                      | Siehe Hinweis 1.                                                                                                                                                 | M6, S2, S3, S11                  |
| **Hinweis 3** · Mikrofon und Kamera nicht auf Anhieb gefunden                                           | Slint: „Geräte“ führt im Raum in eine gesperrte Seite. Web: Seitenleiste.                                                                                        | **M2**, M3, M4                   |
| TASK-0218 · dieselben Begriffe, Zustände, Entscheidungen                                                | Abweichend, bis hin zur Bedeutung von „stumm“.                                                                                                                   | M8, M1, E1                       |
| TASK-0218 · Abläufe Einstieg, Einladung, Quellenfreigabe, Lobby                                         | Siehe oben.                                                                                                                                                      | M3, M4, S1, S4                   |
| TASK-0218 · Aufnahme, Stop/Transfer, Export                                                             | Web gut belegt, aber laut; Slint ohne sichtbare Zeit und ohne Übertragungsansicht im Studio.                                                                     | M6, M7, S8, S12                  |
| TASK-0218 · mobil, Touch, schmal, Safe Areas                                                            | Slint berücksichtigt Safe Areas; Web-Kopfzeile läuft bei 390 px über.                                                                                            | S10                              |
| TASK-0218 · Freigaben, Originalqualität, Teilbestände, Transferzustände, Wiederaufnahme nicht verdecken | Im Review als feste Regel geführt.                                                                                                                               | Abschnitt 10, M4, M6, M7         |

## 5. Gegenüberstellung je Ablauf

### 5.1 Lobby und Einstieg

- **Riverside:** Eine zentrierte Karte, links Vorschau, rechts Formular mit
  einem Hauptknopf (R1). Geräte werden automatisch vorgewählt und geprüft.
  Hinweise blockieren den Beitritt nie.
- **Web:** Keine Lobby. Beim ersten Start liegt der Dialog „Aufnahmeordner
  wählen“ über dem abgedunkelten Studio (W-Bild `web-01-ordnerdialog`). Gäste
  sehen erst „Einladung annehmen“, dann den Ordnerdialog (`web-04`, `web-05`).
  Name und „Raum erstellen“ stehen in der Seitenleiste; bei 390 px sind sie
  nicht sichtbar, die Fläche zeigt nur Vorschau und „Aufnehmen“
  (`web-02-vor-dem-raum-390`).
- **Slint:** Lobby mit zwei Spalten (S-Bild `b14-entry`, A-Bild). Links
  Platzhalterfläche, vier Status-Chips, Karte „Kamera, Mikrofon und
  Lautsprecher“. Rechts „Studio betreten“ mit Name, Einladungslink und einem
  deaktivierten „Beitreten“; „Neuen Raum erstellen“ ist eingeklappt, die
  gespeicherten Räume stehen in einer zweiten Karte.
- **Bewertung:** Keine der beiden führt durch die Schritte. → M3, S1, M4

### 5.2 Geräte (Kamera, Mikrofon, Lautsprecher)

- **Riverside:** In der Lobby drei beschriftete Auswahlfelder. Im Studio über
  den Pfeil an „Audio“ und „Video“ (R4).
- **Web:** Seitenleiste „Quellen“: je Quelle eine Zeile mit Auswahlfeld,
  Format, Pegel, Live-Symbol und „Entfernen“ (`SourceRow.vue`). Kein
  Lautsprecherfeld (keine Ausgabewahl im Code). An den Knöpfen der Steuerleiste
  kein Hinweis auf Geräte.
- **Slint:** In der Lobby Auswahlfeld plus „Verwenden“. Das Feld zeigt
  „Integrierte Kamera“, verwendet wird laut Liste darunter „USB-Kamera“
  (`b14-entry`). Im Raum führt „Geräte“ auf die Einstellungsseite; dort steht
  „Raum geöffnet … Zum Ändern den Raum trennen“, „Geräte anzeigen“ ist
  deaktiviert (`b14-setup-scrolled`).
- **Bewertung:** Kern von Hinweis 3. → M2, M3, M4

### 5.3 Studio, Bühne, Ansichten

- **Riverside:** Bühne über die ganze Fläche, Layoutstreifen auf Knopfdruck,
  Anpinnen je Kachel, Focus view (R2, R6).
- **Web:** Bühne zwischen Seitenleiste (320 px) und Teilnehmer-Spalte (288 px);
  bei 1440 px bleiben rund 780 px für das Bild (`web-06-raum-zu-zweit`).
  Ansicht als drei Textknöpfe über der Bühne. Fokus-Knopf erscheint beim
  Überfahren einer Kachel.
- **Slint:** Bühne breit, Raster und Fokus funktionieren, eigenes Bild klein in
  der Ecke (`b14-initial`, `b14-studio-fokus`). Die Ansichtsknöpfe schweben
  oben rechts und verdecken Kachelinhalt, schmal sogar die erste Kachel
  (`b14-phone-studio-raster`). Antippen einer Kachel fokussiert, ohne dass
  etwas darauf hinweist.
- **Bewertung:** Funktion vorhanden, Platz und Auffindbarkeit fehlen. → M1,
  M5, S6

### 5.4 Steuerleiste

- **Riverside:** R3.
- **Web:** Karte mit Rahmen: Zeit, vier runde Knöpfe ohne Beschriftung
  (Mikrofon, Fotoapparat-Symbol für Kamera, Bildschirm, Pause-Symbol für „Live
  pausieren“), Trennstrich, „Aufnehmen“. Darunter dauerhaft zwei Textknöpfe
  „Live-Kamera sparsam senden“ und „Screen-Live für Native · max. 1280×720“.
  Kein „Verlassen“.
- **Slint:** Vier runde Knöpfe mit Beschriftung (Mikrofon, Kamera, Ton,
  Geräte), daneben zwei breite Pillen „Aufnehmen“ und „Trennen“
  (`b14-initial`). Zwei Formensprachen; „Trennen“ sitzt gleich groß direkt
  neben „Aufnehmen“.
- **Bewertung:** → M5, M2, M4

### 5.5 Teilnehmer und Chat

- **Riverside:** Zwei Einträge in der rechten Leiste. People zeigt je Person
  Vorschaubild, Name, Rolle und Auflösung, dazu ein Menü (R-Bild
  38688793764509).
- **Web:** Feste Spalte ab 1280 px, darunter als Blatt von rechts. Initialen,
  Verbindungspunkt, Zustand („Freigegeben“, „Nimmt auf“, „Lädt Originale hoch“).
  Ungelesen-Punkt am Symbol.
- **Slint:** Panel mit zwei Reitern, einheitliches Personensymbol statt
  Initialen, Zustand als Fließtext („Host · verbunden · …“), Einladungslink als
  Textfeld im Panel. Chat als ein Textblock. Kein Ungelesen-Hinweis.
- **Bewertung:** → S2, S5, K7

### 5.6 Einladen

- **Riverside:** R8.
- **Web:** Knopf „Einladen“ in der Kopfzeile (nur Host), Popover mit Link und
  Kopierknopf samt Rückmeldung (`web-03-einladen`).
- **Slint:** „Einladen“ in der Kopfzeile öffnet ein Popup mit dem Text „Link
  markieren und kopieren“; kein Kopierknopf. Derselbe Link steht zusätzlich im
  Teilnehmer-Panel.
- **Bewertung:** → S4

### 5.7 Aufnahme, Stop, Übertragung

- **Riverside:** Record → Countdown → „Stop“ und „Mark“. Nach dem Stoppen R7.
  Verlassen führt auf eine Seite mit „Rejoin studio“.
- **Web:** „Aufnehmen“ → „Vorbereitung …“ mit „Abbrechen“ → „Stoppen“, Zeit und
  „00:04 in allen Spuren gesichert“ (`web-07-aufnahme-laeuft`). Nach dem
  Stoppen gleichzeitig: Balken oben mit Fortschritt, Hinweisbalken, modaler
  Dialog mit Personenliste (bei Host und Gast, `web-08-…`), Zeile in der
  Teilnehmerliste. Inhaltlich vollständig und ehrlich.
- **Slint:** Ein Knopf „Aufnehmen“/„Stoppen“. Kopfzeile zeigt „REC“ ohne Zeit.
  Der Vorbereitungszustand steht nur im Statustext. Nach dem Stoppen gibt es im
  Studio keine Übertragungsansicht; der Stand steckt im Fließtext der
  Teilnehmerzeile.
- **Bewertung:** → M6, M7, S12

### 5.8 Aufnahmen und Export

- **Riverside:** Außerhalb des Studios (Projektseite); im Studio nur „Go to
  project“.
- **Web:** Reiter „Aufnahmen“ mit „Aktuelle Sitzung“ und „Frühere Sitzungen“,
  Karten je Teilnehmer mit Status („Verifiziert“, „Teilbestand“), „Sitzung
  exportieren“, „Prüfen“ (`web-10-aufnahmen`). Gut lesbar.
- **Slint:** Verwaltungsformular mit Abschnitten „Bestände“, „Exportieren“,
  „Web-Archiv prüfen“: Auswahlfelder mit Kennungen, Zielordner, viele Aktionen.
  Im Raum bleibt die Seite fast leer (`b14-library`).
- **Bewertung:** Slint sollte das Web-Modell übernehmen. → S8

### 5.9 Einstellungen

- **Riverside:** R5.
- **Web:** Kein eigener Ort. Qualität, Quellen, Speicher und Aufnahmefreigabe
  liegen in der Seitenleiste; Darstellung und Diagnose in der Kopfzeile.
- **Slint:** Eigene Seite mit sieben Abschnitten, die die Bühne ersetzt. Mischt
  eigene Knöpfe mit Standard-Widgets; im Raum weitgehend gesperrt.
- **Bewertung:** → S3, S11

### 5.10 Fehler und Status

- **Riverside:** Fast nichts dauerhaft; Status oben rechts, Hinweise als kurze
  Einblendungen.
- **Web:** Bis zu vier Balken unter der Kopfzeile (Übertragung, Aufräumwarnung,
  Fehler, Hinweis). Der Hinweis nennt Ablagepfade („Aufnahme-2026-…-e016efc4-b91
  … Metadaten unter ‚metadata‘“). Der Bereitschaftsgrund steht ganz unten.
- **Slint:** Fehlerband oben, darunter Statuszeile. Unter der Bühne der
  Bereitschaftstext in Fachsprache („Raumzeit wird abgeglichen. Noch kein
  ausreichend aktueller und genauer Zeitbezug.“).
- **Bewertung:** → M6, S9

### 5.11 Schmal und mobil

- **Riverside (App):** Oben „Leave“, Zeit, Einladen; unten ein großer
  Aufnahmeknopf und „•••“ (R-Bild 28759148674205).
- **Web 390 px:** Kopfzeile mit Panel-Symbol, zwei Reitern und vier Symbolen
  ohne Beschriftung; während der Aufnahme wird das letzte Symbol abgeschnitten
  (`web-07-aufnahme-laeuft-390`). Einrichtung als Schublade. Keine
  Safe-Area-Regeln.
- **Slint 390 px:** Brauchbar. Leiste zweizeilig, Aufnehmen und Trennen
  erreichbar, Einstellungen mit Symbolleiste. Der Statusblock belegt vier
  Zeilen (`b14-phone-studio-raster`). Safe Areas berücksichtigt
  (`studio.slint` Z. 505–508).
- **Bewertung:** → S10

## 6. Zielbild für beide Oberflächen

Dieselben drei Ansichten, dieselbe Anordnung, dieselben Wörter:

Lobby:

```
+----------------+-------------------+
|                | Geräte prüfen     |
|                | Name              |
|    Vorschau    | Kamera          v |
|                | Mikrofon        v |
|                | Lautsprecher    v |
|                | Aufnahmeordner    |
|                | [Studio betreten] |
+----------------+-------------------+
```

Studio:

```
+----------------------------------------------+--------+
| LocalTake  Raum     REC 00:12       Einladen | Teiln. |
+----------------------------------------------+ Chat   |
|                                              | Aufn.  |
|                    Bühne                     | Einst. |
|                                              |        |
+----------------------------------------------+        |
|             Bereit zur Aufnahme              |        |
| Aufn. Mikro v Kamera v Ton v Ansicht  Verl.  |        |
+----------------------------------------------+--------+
```

- **Kopfzeile** (56 px): Logo, Raumname, eine Status-Pille (Verbunden / Verbindet
  … / Getrennt / REC mit Zeit), rechts der Übertragungsstand, wenn es einen
  gibt, und „Einladen“ (Host).
- **Bühne:** nimmt allen übrigen Platz.
- **Steuerleiste:** zentriert, eine Zeile, ein Muster (M5).
- **Rechte Leiste** (ab 1100 px, 72 px breit, Symbol über Beschriftung):
  Teilnehmer, Chat, Aufnahmen, Einstellungen. Ein Klick öffnet ein 320 px
  breites Panel neben der Leiste. Darunter wandern die vier Einträge in „Mehr“
  in der Steuerleiste und öffnen als Überlagerung.
- **Schwellen in beiden gleich:** unter 700 px schmal, 700–1099 px mittel
  (Panel als Überlagerung), ab 1100 px breit (Panel angedockt). Web nutzt heute
  768, 1024 und 1280 px.

## 7. Befunde

Jeder Befund nennt Problem, Begründung, Änderung, Dateien und Geltung.
**Muss** = ohne das bleiben Pauls Hinweise offen. **Soll** = deutliche
Verbesserung oder Angleichung. **Kann** = Feinschliff.

### Muss

#### M1 · Ein Gerüst für Web und Slint, dunkles Studio in beiden

- **Problem:** Web ist eine helle Verwaltungsoberfläche mit dauerhaft sichtbarer
  Seitenleiste „Einrichtung“, Reitern und Rahmenkarten
  (`web-06-raum-zu-zweit`). Slint ist ein dunkles Studio mit Lobby,
  Kopfzeilen-Symbolen und Überlagerungen (`b14-initial`). Wer beide nutzt, lernt
  zwei Produkte.
- **Warum:** Hinweis 1 („angleicht“), TASK-0218 („dieselben Entscheidungen“).
  Riverside hat ein Layout für alle.
- **Änderung:** Web übernimmt das Zielbild aus Abschnitt 6. Die Seitenleiste
  entfällt als Dauerelement; ihr Inhalt verteilt sich so: Name, Raum, Geräte
  und Aufnahmeordner in die Lobby (M3); Gerätewahl im Raum an die Knöpfe (M2);
  Qualität, „Bildschirm aufnehmen“, Speicher und Prüfung in das
  Einstellungen-Panel (S3). Das Web-Studio startet dunkel; die Wahl
  Hell/Dunkel/System wandert in die Einstellungen. Slint passt Kopfzeile und
  rechte Leiste an (S2).
- **Dateien:** Web `App.vue` (Z. 80–211), `SetupPanel.vue` (aufteilen in neue
  `LobbyView.vue`, `DeviceMenu.vue`, `SettingsPanel.vue`), `StudioView.vue`,
  `RoomPanel.vue`, `ThemeMenu.vue`, `theme.ts`. Slint `studio.slint`
  (Z. 512–590), `widgets.slint`.
- **Gilt für:** Web (großer Umbau), Slint (Anpassung).

#### M2 · Geräte direkt an Mikrofon, Kamera und Ton

- **Problem:** Slint: Der Knopf „Geräte“ führt im Raum auf eine Seite, auf der
  alles gesperrt ist (`b14-setup-scrolled`). Web: Die Gerätewahl liegt in der
  Seitenleiste, bei 390 px hinter dem Panel-Symbol (`web-06-raum-zu-zweit-390`);
  an den Knöpfen deutet nichts darauf hin.
- **Warum:** Hinweis 3. Riverside R4.
- **Änderung:** Mikrofon, Kamera und Ton erhalten oben rechts einen kleinen
  Pfeil mit eigener Trefferfläche (mindestens 28 × 28 px, auf Touch 44 px über
  den ganzen oberen Rand). Der Knopf selbst schaltet weiter stumm bzw. an.
  - **Mikrofon ▾:** Überschrift „Mikrofon“, aktuelles Gerät mit Häkchen, weitere
    Geräte; im Web der Pegelbalken. Dann „Gerät fehlt?“ und „Alle
    Audioeinstellungen“. Der Lautsprecher steht in Slint im Ton-Menü; im Web
    gibt es heute keine Ausgabewahl, der Abschnitt kommt erst mit der Funktion.
  - **Kamera ▾:** Kameraliste mit Häkchen; bei mehreren Kameras „Im Livebild
    zeigen“ (heute das Funk-Symbol in `SourceRow.vue`); „Alle
    Videoeinstellungen“.
  - **Ton ▾ (Slint):** Ausgabegerät, wo wählbar; sonst die Zeile
    „Windows-Standardausgabe“.
  - **Wenn nicht änderbar:** Das Menü zeigt das aktuelle Gerät, einen Satz zur
    Ursache und die Aktion, die dorthin führt (siehe M4). Während einer
    Aufnahme sind die Einträge deaktiviert mit „Nach der Aufnahme änderbar“ –
    wie bei Riverside.
  - **Slint-Mechanik:** Ein anderes Gerät wählen ruft das vorhandene
    `replace-camera` bzw. `replace-microphone` auf. `replace()` in
    `device_ui.rs` (Z. 167–200) ist nicht an `source-choice-locked` gebunden und
    wirkt zur nächsten Vorbereitung. Hinzufügen und Entfernen bleiben vor dem
    Raum. Der Rundknopf „Geräte“ entfällt.
- **Dateien:** Slint `widgets.slint` (`RoundButton` Z. 121–159 → neuer
  `ControlButton` mit `has-menu`; neues `DeviceMenu` als `PopupWindow`),
  `studio.slint` (Steuerleiste Z. 834–898, Popups neben `menu` Z. 1421 ff.).
  Web `StudioView.vue` (Z. 418–508 → neue `ControlButton.vue` und
  `DeviceMenu.vue` mit dem vorhandenen `dropdown-menu`), `SourceRow.vue` und
  `MissingSource.vue` (Logik `devices()`, `choose`, `showLive` wiederverwenden).
- **Gilt für:** Web und Slint.

#### M3 · Lobby: eine Karte, eine Reihenfolge, Auswahl ist die Wahl

- **Problem (Slint, `b14-entry`, A-Bild):** Zwei konkurrierende Spalten. Die
  Vorschaufläche belegt 260 px und zeigt nur einen Platzhalter. Die Chips
  „Keine Quelle“, „Live: aus“, „Bildschirm aus“, „Ablage aus“ wiederholen in
  interner Sprache, was darunter steht. Das Kamerafeld zeigt ein Gerät, das
  nicht verwendet wird; erst „Verwenden“ übernimmt es, und das Ergebnis
  erscheint an dritter Stelle („Für die Aufnahme verwendet“). Zwei deaktivierte
  Kästchen „… live an den Raum senden“ ohne Begründung. Der Hauptknopf ist
  deaktiviert, ohne zu sagen, warum.
- **Problem (Web):** Es gibt keine Lobby. Der Einstieg ist ein nicht
  schließbarer Dialog über einem halb sichtbaren Studio
  (`web-01-ordnerdialog`); bei 390 px fehlen Name und „Raum erstellen“ auf der
  Fläche ganz.
- **Warum:** Hinweise 2 und 3. Riverside R1.
- **Änderung:** Eine zentrierte Karte (höchstens 1040 px), ab 760 px
  zweispaltig, darunter gestapelt. Rechts in dieser Reihenfolge:
  1. Überschrift „Geräte prüfen“, darunter der Raumname, wenn bekannt.
  2. **Name.**
  3. **Kamera ▾.** Ohne Wahl steht „Kamera wählen …“; kein Gerät ist
     vorausgewählt. Die Auswahl eines Eintrags ist die Freigabe dieser Kamera
     für die Aufnahme – ein Schritt, kein „Verwenden“. Ein Eintrag „Keine
     Kamera“ nimmt sie zurück. Ein grüner Haken am Feld zeigt die Freigabe.
  4. **Mikrofon ▾**, ebenso; im Web mit Pegelbalken.
  5. **Lautsprecher ▾**, wo wählbar; sonst eine Textzeile.
  6. **Im Raum live zeigen** (nur Slint): zwei Schalter „Kamera“ und
     „Mikrofon“ direkt unter den Geräten, mit dem Satz „Aus: Du wirst
     aufgenommen, die anderen sehen und hören dich nicht.“
  7. **Aufnahmeordner:** Ordnername mit „Ändern“ oder „Ordner wählen“. Fehlt
     er, ist die Zeile gelb markiert.
  8. **Hauptknopf** über die ganze Breite: „Studio betreten“, „Raum öffnen“
     oder „Raum erstellen“. Ist er deaktiviert, steht der Grund direkt darunter
     („Name fehlt“).
  9. Klein darunter: „Weitere Kamera oder Mikrofon“, „Bildschirm aufnehmen“,
     „Alle Einstellungen“.

  Die Status-Chips entfallen. Die Vorschaufläche ist in Slint nur groß, wenn es
  ein Vorschaubild gibt; sonst höchstens 120 px hoch mit dem Namen der gewählten
  Kamera (Grenze G2). Im Web zeigt sie die Kamera, sobald sie geöffnet ist. Bei
  700 px Fensterhöhe muss die Karte ohne Scrollen passen.

  Im Web ersetzt die Lobby den Ordnerdialog: Sie ist die Ansicht, solange kein
  Raum geöffnet ist. Der Beitritt per Einladung bleibt vor der Ordnerwahl
  möglich; fehlt der Ordner im Raum, zeigt die Statuszeile (M6) den Grund und
  den Knopf „Ordner wählen“. Ein Dialog bleibt nur für „Ordner erneut
  freigeben“.

- **Dateien:** Slint `studio.slint` Z. 615–763, `widgets.slint` (neues
  `DeviceSelect`; `Chip` entfällt). `device_ui.rs` bleibt unverändert
  (`authorize-camera`, `authorize-microphone`, `remove-source` genügen). Web
  neue `LobbyView.vue` aus `StorageGate.vue` und den Abschnitten Raum, Quellen
  und Speicher von `SetupPanel.vue` (Z. 89–293); `App.vue`.
- **Gilt für:** Web und Slint.

#### M4 · Kein totes Bedienelement im Raum

- **Problem:** Slint zeigt nach einem Beitritt ohne Freigaben Mikrofon, Kamera
  und Ton grau und nicht anklickbar; den Grund liefert nur Fließtext
  (`b14-initial`: „Keine Aufnahmequelle für diesen Raum freigegeben. …
  Originalablage aus. Zum Wählen den Raum trennen, dann Einstellungen ·
  Speicher.“).
- **Warum:** Hinweise 1 und 3. Bei Riverside sind die Knöpfe immer bedienbar.
  LocalTake darf Freigaben nicht im Raum nachholen (G1), muss das aber sagen.
- **Änderung:**
  - **Vor dem Beitritt:** Ohne Kamera, Mikrofon oder Aufnahmeordner heißt der
    Hauptknopf „Ohne Kamera und Mikrofon beitreten“ in neutraler Farbe; darüber
    steht „Im Raum nicht nachholbar – Geräte oben wählen“.
  - **Im Raum drei klar unterscheidbare Zustände je Knopf:** an (neutral),
    stumm bzw. pausiert (rot, durchgestrichen), nicht freigegeben (gedämpft,
    durchgestrichen, Beschriftung „Mikrofon aus“).
  - **Nicht freigegebene Knöpfe bleiben anklickbar.** Sie öffnen das Menü aus
    M2 mit dem Satz „Für diesen Raum nicht freigegeben. Freigaben werden vor
    dem Beitreten gewählt.“ und der Aktion „Raum verlassen und Geräte wählen“.
- **Dateien:** Slint `studio.slint` Z. 841–877 und Z. 727–733, `widgets.slint`
  (`RoundButton`: neuer Zustand `unavailable` neben `off` und `enabled`).
  Web: nicht betroffen, solange Quellen im Raum änderbar bleiben.
- **Gilt für:** Slint.

#### M5 · Eine Steuerleiste nach einem Muster

- **Problem:** Slint mischt runde Knöpfe mit zwei breiten Pillen; „Trennen“
  sitzt gleichgewichtig neben „Aufnehmen“ und trägt einen Telefonhörer. Die
  Ansichtsknöpfe schweben über der Bühne und verdecken Kacheln. Web: Knöpfe
  ohne Beschriftung, Fotoapparat statt Videokamera, ein Pause-Symbol für „Live
  pausieren“ (liest sich wie „Aufnahme pausieren“), kein „Verlassen“, kein
  Ton-Knopf, zwei Feinregler als Dauerknöpfe darunter.
- **Warum:** Hinweise 1 und 2. Riverside R3.
- **Änderung:** Gemeinsame Leiste, zentriert, eine Zeile:

  **Aufnehmen** · Mikrofon ▾ · Kamera ▾ · Ton ▾ · Bildschirm · Ansicht ·
  (Mehr) · **Verlassen**

  - Jeder Knopf: Symbol 22 px über 11–12 px Beschriftung, Fläche 56–64 × 56 px,
    Radius 12 px. Keine Pillen.
  - **Aufnehmen:** rot gefüllt, Beschriftung „Aufnehmen“ bzw. „Stoppen“. Gäste
    sehen an derselben Stelle ein Statusfeld „Host startet“ statt eines
    deaktivierten Hauptknopfs.
  - **Ton:** nur Slint; im Web fehlt die Funktion.
  - **Bildschirm:** nur wo unterstützt.
  - **Ansicht:** öffnet ein kleines Menü mit Raster, Fokus, „Eigenes Bild“; in
    Slint zusätzlich „Kamerabilder pausieren“ und „Bildschirmbilder pausieren“
    (heute im ⋮-Menü).
  - **Mehr:** nur schmal; enthält Teilnehmer, Chat, Aufnahmen, Einstellungen.
  - **Verlassen:** rotes Symbol `log-out`, ganz rechts mit Abstand. Während
    Aufnahme oder Übertragung folgt eine Rückfrage (M7).
  - **Wegfallen aus der Leiste:** „Live pausieren“ (Web) wird zu
    „Liveübertragung pausieren (Aufnahme läuft weiter)“ im Menü „Mehr“;
    „Live-Kamera sparsam senden“ und „Screen-Live für Native“ gehen in
    Einstellungen · Verbindung.
  - **Symbole in beiden gleich:** `mic`/`mic-off`, `video`/`video-off`,
    `volume-2`/`volume-x`, `screen-share`/`screen-share-off`, `layout-grid`,
    `ellipsis`, `log-out`, `circle`/`square`.

- **Dateien:** Slint `room-actions.slint` (Z. 6–50: zwei getrennte Knöpfe,
  „Trennen“ → „Verlassen“), `studio.slint` (schwebende Ansicht Z. 793–807
  entfernen; Leiste Z. 834–898; Menü Z. 1421–1445), `widgets.slint`,
  `icons/` und `scripts/native-icons.mjs` (`log-out` ergänzen, `phone-off`
  entfällt). Web `StudioView.vue` (Ansicht Z. 210–237, Leiste Z. 382–567,
  Feinregler Z. 568–592), `SetupPanel.vue` Z. 129–136 („Raum verlassen“).
- **Gilt für:** Web und Slint.

#### M6 · Eine Statuszeile, und die Aufnahmezeit in beiden

- **Problem:** Slint zeigt unter der Bühne bis zu vier Zeilen Fachtext und
  keine Aufnahmezeit; die Kopfzeile sagt nur „REC“. Web zeigt Zeit und „in allen
  Spuren gesichert“ gut, aber den Bereitschaftsgrund ganz unten und einen
  Hinweisbalken mit Ablagepfaden; während der Aufnahme steht in der
  Seitenleiste „Aufnahmefreigabe ist ausgeschaltet.“ (`web-07-aufnahme-laeuft`).
- **Warum:** Hinweise 1 und 2 (Ausblenden). Riverside zeigt dort nichts;
  LocalTake hat mehr zu sagen, aber nicht alles gleichzeitig.
- **Änderung:** Über der Steuerleiste genau eine Zeile, zentriert, einzeilig:
  Symbol und Kurzgrund. Ein Klick klappt die bisherigen Langtexte auf.

  | Zustand             | Zeile                                              | Farbe   |
  | ------------------- | -------------------------------------------------- | ------- |
  | Bereit              | „Bereit zur Aufnahme“                              | grün    |
  | Eigener Grund       | „Noch nicht bereit: Aufnahmeordner fehlt“ + Aktion | gelb    |
  | Andere nicht bereit | „Warte auf Alex: richtet Geräte ein“               | neutral |
  | Gast                | „Der Host startet die Aufnahme“                    | neutral |
  | Vorbereitung        | „Aufnahme wird vorbereitet …“                      | neutral |
  | Fehler einer Spur   | „Spur ausgefallen: Kamera 1“ – bleibt stehen       | rot     |

  Fehler, Warnungen und Teilbestände bleiben immer sichtbar und nie nur im
  Aufklapper. Die Kopfzeilen-Pille zeigt in beiden „● REC 00:12“; daneben,
  gedämpft, „gesichert bis 00:10“. Dieser zweite Wert ist LocalTakes Stärke und
  bleibt stehen.

- **Dateien:** Slint `studio.slint` Z. 820–832 und Z. 544–550; `main.rs`
  Z. 818–882 (Kurzgrund und Details trennen, Laufzeit und gesicherte Zeit als
  eigene Werte – nur Aufbereitung für die Anzeige). Web `StudioView.vue`
  Z. 385–417 und Z. 593–599; `runtime.ts` (`readinessReason`, `startBlocked`
  liefern die Gründe bereits; Wortlaut der Hinweise kürzen).
- **Gilt für:** Web und Slint.

#### M7 · Übertragung nach dem Stoppen: gleich, ruhig, nicht modal

- **Problem:** Web meldet die Übertragung an vier Stellen zugleich und öffnet
  bei Host und Gast einen modalen Dialog, dessen einziger Knopf „Offen lassen
  und weiter übertragen“ wie eine Entscheidung wirkt
  (`web-08-uebertragung-host`). Slint zeigt im Studio keinen Fortschritt je
  Teilnehmer: `ParticipantRow` kennt nur einen Text (`main.rs` Z. 1040–1096),
  sichtbar nur bei geöffnetem Panel.
- **Warum:** TASK-0218 (Stop/Transfer in beiden gleich). Riverside R7.
- **Änderung:** Eine Karte „Übertragung“, nicht modal, unten mittig über der
  Steuerleiste (schmal: als Blatt von unten, einklappbar zur Pille). Je
  Teilnehmer: Initialen, Name, Rolle, Zustand im bestätigten Wortlaut
  („Sendet an den Host 37 %“, „Wird empfangen“, „Vollständig“, „Teilbestand“,
  „Aufnahmedauer ungeprüft“, „Keine Originale“), Balken. Darüber ein Satz:
  „Fenster offen lassen, bis alle Originale gesichert sind.“ Die Kopfzeilen-
  Pille zeigt „↑ Originale 37 %“, danach „✓ Alle Originale gesichert“ oder
  dauerhaft „⚠ Unvollständig“. Die Karte schließt sich nicht von selbst,
  solange etwas offen oder unvollständig ist.

  Modal wird es nur bei „Verlassen“ während Aufnahme oder Übertragung:
  Hauptknopf „Bleiben“, daneben „Unterbrechen und verlassen“, mit dem
  vorhandenen Satz zur Wiederaufnahme über denselben Raumlink.

- **Dateien:** Web `UploadStatus.vue` (Balken Z. 66–134 → Pille und Karte;
  Dialog Z. 135–207 nur noch bei `leaveRequested`), `SessionProgress.vue`
  (unverändert wiederverwenden), `App.vue` Z. 146. Slint `studio.slint` (neue
  Karte; `ParticipantRow` Z. 14 um Zustand und Fortschritt erweitern),
  `main.rs` Z. 1040–1096, `room-actions.slint` (Rückfrage).
- **Gilt für:** Web (umordnen), Slint (ergänzen).

#### M8 · Gemeinsame Begriffe verbindlich machen

- **Problem:** Dieselbe Sache heißt verschieden, und dieselben Wörter meinen
  Verschiedenes (Tabelle in Abschnitt 8).
- **Warum:** TASK-0218 („dieselben Begriffe“).
- **Änderung:** Die Spalte „Gemeinsam“ aus Abschnitt 8 gilt für alle sichtbaren
  Texte, Tooltips und zugänglichen Namen. „Quelle“, „Originalablage“,
  „Ablage“, „Bestand“, „Raumaudio“ und „Screen live“ verschwinden aus der
  ersten Ebene und bleiben nur in Details und Diagnose.
- **Dateien:** `studio.slint`, `room-actions.slint`, `macos-screen.slint`,
  `screen-live.slint`, Statustexte in `main.rs`; Web alle Dateien unter
  `studio/`, `state.ts` (Z. 42–92), Texte in `runtime.ts`.
- **Gilt für:** Web und Slint.

### Soll

#### S1 · Einstieg: der eigene Raum zuerst

- **Problem:** Die Slint-Karte „Studio betreten“ verlangt einen Einladungslink.
  Wer hostet, muss „Neuen Raum erstellen“ aufklappen oder in der zweiten Karte
  einen Eintrag finden, dessen Beschriftung aus Name, Server-Adresse und
  Raumkennung besteht und abgeschnitten wird (A-Bild; `main.rs` Z. 1117).
- **Warum:** Hinweis 2 (Positionierung). Der häufigste Weg des Hosts ist der
  eigene Raum.
- **Änderung:** Oben in der Lobby ein Umschalter „Eigener Raum“ | „Mit
  Einladung“. Vorbelegt ist „Mit Einladung“, wenn LocalTake über einen
  Einladungslink geöffnet wurde, sonst „Eigener Raum“. Dort: „Zuletzt
  verwendet“ als Liste (Raumname fett, Server klein, ganze Zeile wählbar,
  Hauptknopf „Raum öffnen“) und „Neuer Raum“ (Raumname; der Server nur, wenn
  noch keiner bekannt ist oder er abweichen soll).
- **Dateien:** `studio.slint` Z. 721–760 und Z. 8 (`SavedRoomRow` mit Name und
  Server getrennt), `main.rs` Z. 1112–1119. Web `LobbyView.vue`.
- **Gilt für:** Slint, Web sinngemäß.

#### S2 · Rechte Leiste statt Kopfzeilen-Sammlung

- **Problem:** Die Slint-Kopfzeile trägt Status, Einladen, Teilnehmer, Chat,
  Aufnahmen, Einstellungen und ⋮. Web hat Reiter, Einladen, Teilnehmer,
  Darstellung und Diagnose.
- **Warum:** Hinweise 1 und 2. Riverside R5.
- **Änderung:** Wie in Abschnitt 6. Das ⋮-Menü entfällt; seine Einträge gehen
  nach „Ansicht“ (Bilder pausieren, eigene Vorschau), in die Statuszeile („Neu
  verbinden“ erscheint nur bei Verbindungsverlust als Aktion) und in
  Einstellungen · Info („Über LocalTake“). Die doppelte Panel-Definition in
  Slint (angedockt Z. 900–955, Überlagerung Z. 958–1013) wird ein Baustein.
- **Dateien:** `studio.slint` Z. 551–588, 900–1013, 1421–1445. Web `App.vue`
  Z. 88–145 und Z. 192–209.
- **Gilt für:** Web und Slint.

#### S3 · Einstellungen: im Raum als Panel, neu geschnitten, einheitlich

- **Problem:** Die Slint-Einstellungen ersetzen die Bühne, zeigen im Raum
  überwiegend Gesperrtes und mischen eigene Knöpfe mit Standard-Widgets
  (`Button`, `CheckBox`, `ComboBox`). `macos-screen.slint` und
  `screen-live.slint` nutzen ungestaltete Standardtexte und ein fest
  eingetragenes Rot (`#c43832`). Sieben Abschnitte, darunter „Live und
  Vorschau“ und „Originalmaske“, die niemand sucht.
- **Warum:** Hinweis 1 (nur Gebrauchtes). Riverside R5.
- **Änderung:** Im Raum öffnet „Einstellungen“ ein Panel mit dem, was jetzt
  änderbar ist (Aufnahmequalität für den Host, Ton, Ansicht), und der Zeile
  „Alle Einstellungen“. Gesperrtes wird dort nicht deaktiviert gezeigt, sondern
  in einem Satz zusammengefasst („Geräte und Aufnahmeordner lassen sich nach
  dem Verlassen ändern“). Die volle Seite hat fünf Abschnitte:
  - **Audio:** Mikrofon, Lautsprecher, „Mikrofon live zeigen“, „Mikrofon im
    Original stummschalten“.
  - **Video:** Kamera, „Kamera live zeigen“, eigene Vorschau, „Kamera im
    Original schwärzen“.
  - **Bildschirm.**
  - **Aufnahme:** Qualität, Aufnahmeordner.
  - **Erweitert:** Geräteliste, Verbindung, Plattformhinweise, Info.

  Ein Satz Bedienelemente: Knopf (primär, neutral, still), Schalter, Auswahl –
  aus `widgets.slint`, nicht aus den Standard-Widgets.

- **Dateien:** `studio.slint` Z. 1015–1277, `widgets.slint` (Schalter,
  Auswahl), `macos-screen.slint`, `screen-live.slint`,
  `android-screen-live-consent.slint`. Web neue `SettingsPanel.vue`.
- **Gilt für:** Slint, Web (neu).

#### S4 · Einladen mit Kopierknopf, an einer Stelle

- **Problem:** Slint: „Link markieren und kopieren“ ohne Knopf; der Link steht
  zusätzlich als Textfeld im Teilnehmer-Panel.
- **Warum:** Riverside R8; Web kann es bereits.
- **Änderung:** „Einladen“ in der Kopfzeile und als erste Zeile im
  Teilnehmer-Panel öffnen dasselbe Popup: Link, Knopf „Link kopieren“ mit
  Rückmeldung „Kopiert“ (zwei Sekunden), darunter „Nur an gewünschte Teilnehmer
  weitergeben“. Das Textfeld im Panel entfällt. In Slint über `select-all()`
  und `copy()` des Eingabefelds oder einen Rückruf an Rust; vor der Umsetzung
  gegen die verwendete Slint-Version prüfen.
- **Dateien:** `studio.slint` Z. 932–936, 988–992, 1446–1466. Web
  `InviteButton.vue` (bleibt), `RoomPanel.vue` (Zeile ergänzen).
- **Gilt für:** Slint, Web (klein).

#### S5 · Teilnehmer und Chat angleichen

- **Problem:** Slint zeigt ein Einheitssymbol und Fließtext („Host · verbunden
  · Direktverbindung bereit“), Web Initialen und „Freigegeben“. Kein
  Ungelesen-Hinweis in Slint.
- **Änderung:** In beiden: Initialen-Kreis mit Verbindungspunkt, Name („· Du“),
  darunter Rolle und ein Zustand aus der gemeinsamen Liste; rechts kleine
  Symbole für Mikrofon und Kamera (an, stumm, aus). Kopf „Teilnehmer · 2/4“.
  Ungelesen-Punkt am Chat-Eintrag. „Direktverbindung …“ nur bei Problemen.
- **Dateien:** `studio.slint` Z. 914–938, `main.rs` Z. 1040–1096. Web
  `RoomPanel.vue` Z. 12–20 („Freigegeben“ → „Bereit“).
- **Gilt für:** Slint, Web (Wortlaut).

#### S6 · Bühne: Kachelaktionen, Stumm-Symbol, gleiche Akzentfarbe

- **Problem:** In Slint weist nichts darauf hin, dass ein Tipp auf eine Kachel
  fokussiert; ein Stumm-Symbol je Kachel fehlt. Der Fokusrahmen ist in Slint
  violett, im Web himmelblau.
- **Änderung:** Jede Kachel zeigt beim Überfahren (Touch: nach einem Tipp für
  drei Sekunden) oben rechts „Anheften“ (`pin`); die angeheftete Kachel zeigt
  „Lösen“. Unten links Name und Rolle der Quelle („Alex · Kamera“), daneben
  `mic-off`, wenn stumm. Eine Akzentfarbe für Fokus und aktive Zustände in
  beiden (Vorschlag: `#8b7bff` aus `widgets.slint`). Das Wort „Fokus“ bleibt
  für die Ansicht, „Anheften“ für die Kachel.
- **Dateien:** `widgets.slint` (`Tile` Z. 278–326, `Theme` Z. 2–15),
  `studio.slint` (`Stage` Z. 98–146). Web `StudioView.vue` Z. 79–92 und
  Z. 294–379.
- **Gilt für:** Web und Slint.

#### S7 · „Ton aus“ nach dem Beitritt muss auffallen

- **Problem:** Nativ ist der Ton der anderen nach jedem Raumöffnen aus
  (`studio.slint` Z. 1245). Der Knopf zeigt das nur über ein graues Symbol;
  anders als Mikrofon und Kamera wird er nicht rot (`off` ist nicht gesetzt,
  Z. 857–863).
- **Warum:** Wer beitritt und nichts hört, hält die App für defekt.
- **Änderung:** „Ton aus“ in derselben roten, durchgestrichenen Darstellung wie
  ein stummes Mikrofon. Beim ersten Mal im Raum ein Hinweis am Knopf: „Ton der
  anderen ist aus – einschalten“, der beim ersten Klick verschwindet. Ob der
  Ton künftig nach einer Kopfhörer-Frage direkt an ist, entscheidet E2.
- **Dateien:** `studio.slint` Z. 857–863, `widgets.slint`.
- **Gilt für:** Slint.

#### S8 · Aufnahmen: Sitzungskarten auch in Slint

- **Problem:** Slint zeigt ein Formular aus Auswahlfeldern mit Kennungen und
  mehr als zehn Aktionen; im Raum fast nichts (`b14-library`). Web zeigt Sitzungen
  als Karten mit Status und einer Aktion je Karte (`web-10-aufnahmen`).
- **Änderung:** Slint übernimmt das Web-Modell: Liste der Sitzungen (Datum,
  Teilnehmer, Status), aufgeklappt Karten je Teilnehmer mit Spuren, Größe und
  Status („Vollständig“, „Teilbestand“, „Aufnahmedauer ungeprüft“). Je Karte
  „Exportieren“; Ziel und Art fragt ein Blatt ab. „Weitere Aktionen“ bleibt
  als Menü je Karte. Leerzustände mit Handlung: „Noch keine Aufnahme“ bzw.
  „Kein Aufnahmeordner gewählt – Ordner wählen“. Im Raum: „Export nach dem
  Verlassen“, die Liste bleibt lesbar.
- **Dateien:** `studio.slint` Z. 1279–1416; `export_ui.rs` und `main.rs` nur
  für die Aufbereitung der Liste (heute Textblock `archive-catalog`). Web
  bleibt.
- **Gilt für:** Slint.

#### S9 · Meldungen: ein Bereich, klare Rangfolge, keine Pfade im Balken

- **Problem:** Web stapelt bis zu vier Balken; der Hinweis nach der Aufnahme
  nennt Ordner- und Metadatennamen.
- **Änderung:** Ein Meldungsbereich unter der Kopfzeile, höchstens eine Meldung
  sichtbar, Rangfolge Fehler → Warnung → Hinweis; weitere als Zähler („+2“).
  Fehler bleiben bis zum Schließen. Erfolgshinweise ohne Dateibezug
  verschwinden nach sechs Sekunden. Datei- und Übertragungszustände stehen nie
  in einer flüchtigen Meldung, sondern in Pille und Karte (M7). Pfade und
  Kennungen hinter „Details“.
- **Dateien:** Web `App.vue` Z. 146–185, Hinweistexte in `runtime.ts`. Slint
  `studio.slint` Z. 591–611 (bereits nah daran).
- **Gilt für:** Web, Slint (Wortlaut).

#### S10 · Schmal, mobil, Touch

- **Problem:** Web-Kopfzeile läuft bei 390 px über; Symbole ohne Beschriftung;
  keine Safe-Area-Regeln (`index.html` ohne `viewport-fit=cover`, kein
  `env(safe-area-inset-*)`). Slint: Trefferflächen unter 44 px (`IconButton`
  40 px, `Chip` 34 px, `Details` 32 px); der Statusblock nimmt der Bühne Platz.
- **Änderung:** Unter 700 px in beiden: Kopfzeile nur „Verlassen“ links,
  Status-Pille mit Zeit in der Mitte, „Einladen“ rechts (wie Riverside mobil).
  „Verlassen“ wandert dafür aus der Steuerleiste in die Kopfzeile; die Leiste
  zeigt Aufnehmen, Mikrofon, Kamera, Ton, Mehr. Alles Weitere in „Mehr“.
  Statuszeile einzeilig (M6). Trefferflächen mindestens 44 × 44 px. Web:
  `viewport-fit=cover` im Viewport-Eintrag und am unteren Rand der Abstand
  `max(12px, env(safe-area-inset-bottom))`, seitlich entsprechend.
- **Dateien:** Web `apps/client/index.html`, `App.vue`, `StudioView.vue`.
  Slint `widgets.slint`, `studio.slint` (schmale Zweige).
- **Gilt für:** Web und Slint.

#### S11 · Web: Diagnose und Feinregler aus der Hauptfläche

- **Problem:** „Diagnose“ steht dauerhaft in der Kopfzeile und im Ordnerdialog;
  die Darstellungswahl ebenfalls.
- **Änderung:** Beides nach Einstellungen · Erweitert. In der Lobby ein
  unauffälliger Link „Problem melden / Diagnose“.
- **Dateien:** `App.vue` Z. 143–144, `StorageGate.vue` Z. 66,
  `DiagnosticsPanel.vue` Z. 104–116, `ThemeMenu.vue`.
- **Gilt für:** Web.

#### S12 · Aufnahmevorbereitung in Slint sichtbar machen

- **Problem:** `RoomActions` kennt nur „Aufnehmen“ und „Stoppen“
  (`room-actions.slint` Z. 20–35). Die Vorbereitung steht nur im Statustext.
  Web zeigt „Vorbereitung …“ mit Drehsymbol und „Abbrechen“.
- **Änderung:** Derselbe dritte Zustand in Slint: Knopf „Wird vorbereitet …“
  mit Fortschrittssymbol; für den Host daneben „Abbrechen“.
- **Dateien:** `room-actions.slint`, `studio.slint`, `main.rs` Z. 818–845
  (Phase als eigener Wert).
- **Gilt für:** Slint.

### Kann

Kurz gefasst; jeweils Problem → Änderung, dann Dateien und Geltung.

- **K1 · Ruhemodus beim Aufnehmen.** Während der Aufnahme lenken Leisten vom
  Gespräch ab; Riverside blendet sie in der Focus view aus. → Steuerleiste und
  rechte Leiste verschwinden nach vier Sekunden ohne Eingabe, eine Bewegung
  holt sie zurück. Die Kopfzeilen-Pille mit REC, Zeit und „gesichert“ sowie
  Fehler bleiben immer sichtbar (G7). Dateien: `studio.slint`,
  `StudioView.vue`. Web und Slint.
- **K2 · Eigenes Bild verschieben und einklappen.** Das eigene Bild sitzt fest
  unten rechts und kann Inhalte verdecken; Hinweis 1 nennt es ausdrücklich. →
  In jede Ecke ziehbar, zu einer kleinen Leiste einklappbar. Dateien: `Stage`
  in `studio.slint` Z. 156–170, `StudioView.vue` Z. 244–292. Web und Slint.
- **K3 · Tastenkürzel.** Es gibt keine; Riverside nutzt Alt+1 … 7 für Layouts
  und die Leertaste zum kurzen Sprechen. → M Mikrofon, V Kamera, 1/2
  Raster/Fokus, im Tooltip genannt. Dateien: `studio.slint` (`FocusScope`),
  `StudioView.vue`. Web und Slint (Desktop).
- **K4 · Gerätetest in der Lobby.** Vor dem Beitritt lässt sich nicht hören,
  ob Lautsprecher und Mikrofon stimmen; Riverside hat „Test“ neben beiden. →
  Testton und kurze Mikrofonwiedergabe, nur soweit ohne zusätzliche
  Quellenöffnung möglich. Dateien: Lobby in `studio.slint`, `LobbyView.vue`.
  Zuerst Web.
- **K5 · Kachel füllen oder einpassen.** Im Raster bleiben Ränder schwarz
  (`b14-initial`); Riverside trennt „Grid fill“ und „Grid fit“. → Standard
  bleibt „einpassen“; „füllen“ als Option im Ansicht-Menü, nur für Kameras,
  nur in der Ansicht. Dateien: `Tile` in `widgets.slint`, `StreamVideo.vue`.
  Web und Slint.
- **K6 · „Alex ist schon im Studio“.** Die Lobby sagt nicht, wer wartet;
  Riverside zeigt es unter dem Hauptknopf. → Eine Zeile dort, sofern der Server
  das vor dem Beitritt liefert. Dateien: Lobby in beiden.
- **K7 · Chat als Nachrichtenliste in Slint.** Der Chat ist ein einziger
  Textblock. → Name klein, Text darunter, wie im Web; braucht ein Modell statt
  der Zeichenkette `chat`. Dateien: `studio.slint` Z. 939–953, `main.rs`
  Z. 1103–1111. Slint.

## 8. Gemeinsame Begriffe

| Sache                           | Web heute                                                                           | Slint heute                                                | Gemeinsam                                                                                                                           |
| ------------------------------- | ----------------------------------------------------------------------------------- | ---------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| Beitreten                       | „Einladung annehmen“                                                                | „Beitreten“, „Studio betreten“                             | **Studio betreten**                                                                                                                 |
| Raum anlegen, wieder öffnen     | „Raum erstellen“                                                                    | „Neuen Raum erstellen“, „Öffnen“                           | **Raum erstellen**, **Raum öffnen**, Liste **Zuletzt verwendet**                                                                    |
| Raum verlassen                  | „Raum verlassen“                                                                    | „Trennen“                                                  | **Verlassen**; nach Verbindungsverlust **Neu verbinden**                                                                            |
| Speicherort                     | „Speicher“, „Aufnahmeordner“, „Speicherordner“                                      | „Speicher“, „Originalablage“, „Ablage aus/bereit“          | **Aufnahmeordner**; die Dateien heißen **Originale**                                                                                |
| Geräte                          | „Quellen“                                                                           | „Quelle(n)“, „Geräte“, „Kamera & Mikrofon“                 | **Kamera**, **Mikrofon**, **Lautsprecher**; Sammelwort **Geräte**                                                                   |
| Gerät für die Aufnahme zulassen | durch Öffnen                                                                        | „Verwenden“, „freigeben“, „gesperrt“                       | **gewählt** / **nicht gewählt**; in Details „für die Aufnahme freigegeben“                                                          |
| Bereit melden                   | „Aufnahme freigeben“, Zustand „Freigegeben“                                         | Bereitschaftstext                                          | **Bereit** / **Noch nicht bereit: Grund**                                                                                           |
| Mikrofon stumm                  | „Stummschalten“ (wirkt auch im Original)                                            | „Live-Audio pausieren“ (nur live)                          | Knopf **Mikrofon**, Zustand **stumm**; Geltung im Tooltip (E1)                                                                      |
| Kamera aus                      | „Kamera aus“ (wirkt auch im Original)                                               | „Live-Kamera pausieren“ (nur live)                         | Knopf **Kamera**, Zustand **aus**; Geltung im Tooltip (E1)                                                                          |
| Original stumm oder schwarz     | –                                                                                   | „Originalmaske“                                            | **Im Original stummschalten** / **schwärzen**                                                                                       |
| Live-Senden                     | „Live pausieren“                                                                    | „live an den Raum senden“, „Live-Kamera“, „Live-Audio“     | **Live zeigen** (Schalter), **Liveübertragung pausieren** (Menü)                                                                    |
| Bildschirm                      | „Bildschirm teilen“, „Bildschirm mit aufnehmen“                                     | „Screen live“, „Für Raumaufnahme freigeben“                | **Bildschirm teilen** (live), **Bildschirm aufnehmen** (Original)                                                                   |
| Ton der anderen                 | –                                                                                   | „Ton“, „Raumaudio“                                         | **Ton**                                                                                                                             |
| Ansicht                         | „Raster“, „Fokus“, „Eigenes Bild“                                                   | ebenso                                                     | bleibt; Gruppe **Ansicht**, je Kachel **Anheften**                                                                                  |
| Aufnahme                        | „Aufnehmen“, „Vorbereitung …“, „Stoppen“                                            | „Aufnehmen“, „Stoppen“                                     | **Aufnehmen**, **Wird vorbereitet …**, **Stoppen**                                                                                  |
| Zustand der Originale           | „Gesichert“, „Vollständig“, „Verifiziert“, „Teilbestand“, „Aufnahmedauer ungeprüft“ | „vollständig“, „wird gesichert“, „Teilbestand“, „Bestände“ | **Nimmt auf · Wird gesichert · Gesichert · Wird übertragen · Vollständig · Teilbestand · Aufnahmedauer ungeprüft · Fehlgeschlagen** |
| Bibliothek                      | „Aufnahmen“, „Sitzung“                                                              | „Aufnahmen“, „Bestände“                                    | **Aufnahmen**, darin **Sitzungen**                                                                                                  |
| Einrichtung                     | „Einrichtung“                                                                       | „Einstellungen“                                            | **Einstellungen**                                                                                                                   |

## 9. Was sichtbar ist und was ins Menü gehört

| Zustand          | Immer sichtbar                                                                                      | Auf einen Klick                                           | In Einstellungen                                   |
| ---------------- | --------------------------------------------------------------------------------------------------- | --------------------------------------------------------- | -------------------------------------------------- |
| Lobby            | Name, Kamera, Mikrofon, Lautsprecher, Live-Schalter (Slint), Aufnahmeordner, Hauptknopf, Raumwahl   | weitere Kamera/Mikrofon, Bildschirm aufnehmen             | Qualität, Geräteliste, Plattformhinweise, Diagnose |
| Studio, bereit   | Bühne mit Namen, Steuerleiste, eine Statuszeile, Status-Pille, „Einladen“ (Host)                    | Gerätemenüs, Ansicht, Teilnehmer, Chat, Aufnahmen         | alles Übrige                                       |
| Aufnahme läuft   | zusätzlich REC mit Zeit und „gesichert bis“; „Stoppen“ (Host)                                       | wie oben; Gerätemenüs zeigen „nach der Aufnahme änderbar“ | nur lesend                                         |
| Nach dem Stoppen | zusätzlich Übertragungs-Pille und Karte, bis alles gesichert oder als unvollständig ausgewiesen ist | Einzelheiten je Person                                    | –                                                  |
| Jederzeit        | Fehler, Warnungen, Teilbestände, laufende Vorgänge mit Abbruch                                      | Langtext hinter „Details“                                 | –                                                  |

Aus der ersten Ebene verschwinden: Status-Chips der Lobby, „Geräte“-Knopf,
⋮-Menü, schwebende Ansichtsknöpfe, „Live-Kamera sparsam senden“, „Screen-Live
für Native“, „Diagnose“, Darstellungswahl, Einladungslink als Textfeld,
Raumzeit-Text, Ablagepfade.

## 10. Grenzen der Übertragbarkeit

Wo Riversides Lösung LocalTakes Freigaben, Originale, Transfer oder Teilbestände
verdecken würde, gilt stattdessen:

- **G1 · Freigaben im Raum nachholen.** Riverside lässt Geräte im Studio frei
  wechseln und zuschalten. LocalTake nativ wählt Quellen und Live-Freigaben vor
  dem Raum; im Raum ist nur der Ersatz einer bereits gewählten Quelle möglich.
  Nicht übernehmen. Stattdessen macht die Lobby die Wahl unübersehbar (M3), der
  Beitritt ohne Geräte wird benannt, und die Knöpfe im Raum erklären sich (M4).
- **G2 · Kameravorschau in der Lobby.** Riverside zeigt sofort „so wirst du
  aufgenommen“. Slint öffnet vor dem Raum keine Kamera; die eigene Vorschau
  braucht eine Freigabe, einen Raum und den Aufnahmeordner (`studio.slint`
  Z. 1168). Web öffnet Standardgeräte erst nach der Ordnerfreigabe. Nicht
  übernehmen: eine automatisch geöffnete Kamera. Stattdessen kompakte Fläche
  mit Gerätename; allein im Raum füllt das eigene Bild die Bühne (vorhanden)
  und dient als Kontrolle.
- **G3 · Automatische Gerätewahl.** Riverside wählt Kamera, Lautsprecher und
  Mikrofon selbst („Find the best mic“). Nativ gilt: keine automatische Wahl.
  Die Felder starten mit „… wählen“; die Auswahl aus der Liste ist die
  ausdrückliche Freigabe. Eine Vorauswahl der ersten Listenposition wäre eine
  stillschweigende Wahl und ist ausgeschlossen (E4).
- **G4 · „Uploaded ✓“.** Riverside lädt in die Cloud, auch im Hintergrund, und
  meldet einen Haken. LocalTake überträgt direkt an den Host-PC, nur solange
  beide verbunden sind. „Vollständig“ heißt: beim Host empfangen und geprüft.
  Nicht übernehmen: ein einzelner optimistischer Haken, selbstschließende
  Erfolgsmeldungen, „du kannst jetzt schließen“ vor der Bestätigung.
  Stattdessen Zustand je Teilnehmer im bestätigten Wortlaut, „Teilbestand“ und
  „Aufnahmedauer ungeprüft“ bleiben stehen, Wiederaufnahme über denselben
  Raumlink wird genannt (M7).
- **G5 · Bedeutung von „stumm“.** Bei Riverside wird ein stummes Mikrofon auch
  nicht aufgenommen. Im Web gilt dasselbe (`capture/manager.ts` Z. 333–339).
  Nativ pausiert der Knopf nur das Live-Signal, das Original läuft weiter; das
  Original wird getrennt maskiert. Nicht stillschweigend angleichen. Bis zur
  Entscheidung E1 nennt der Tooltip die Geltung: „Stumm – auch im Original“
  (Web) bzw. „Live stumm – Original läuft weiter“ (Slint).
- **G6 · Layout gilt für andere und für die Aufnahme.** Bei Riverside folgt die
  Ansicht der Gäste dem Host und prägt die Cloud-Aufnahme. In LocalTake ist die
  Ansicht rein lokal und berührt kein Original. Übernehmen: Raster, Fokus,
  Anheften, eigenes Bild. Nicht übernehmen: „Host folgen“.
- **G7 · Bedienelemente ausblenden.** Focus view blendet beim Aufnehmen alles
  aus. In LocalTake dürfen REC, Zeit, „gesichert bis“, Fehler und Teilbestände
  nie ausgeblendet werden (K1).
- **G8 · Nichts blockiert den Beitritt.** Bei Riverside sind alle Hinweise
  unverbindlich. LocalTake darf die Aufnahme sperren, solange der
  Aufnahmeordner fehlt – als Zeile in Lobby und Statuszeile mit der passenden
  Aktion, nicht als Dialog über dem Studio.
- **G9 · Fernzugriff auf Gästegeräte.** Riverside-Hosts können Gäste stumm
  schalten und Gerätewechsel anstoßen. Nicht übernehmen; Freigaben sind
  persönlich.
- **G10 · Umfang.** Brand, Text, Media, Script, React, Live stream, Scenes und
  Mark haben in LocalTake kein Gegenstück und werden nicht nachgebaut.
- **G11 · Gestaltungsmittel.** Übernommen werden Struktur und Bedienlogik.
  Farben, Schriften, Symbole und Bilder bleiben eigene (Lucide, eigenes
  Farbschema).

## 11. Was bereits passt

Beim Umbau erhalten:

- Slint: dunkles Farbschema und Lucide-Symbole; Bühnenlogik für Raster, Fokus
  und eigenes Bild; ein Aufnahmeknopf nach gemeinsamem Take-Zustand;
  Safe-Area-Berücksichtigung; gemessene Bildzeiten.
- Web: Zeit mit „in allen Spuren gesichert“; Personenliste mit Fortschritt
  (`SessionProgress.vue`); Rückfrage beim Verlassen während der Übertragung;
  Sitzungskarten unter „Aufnahmen“; Einladen mit Kopierknopf; Ungelesen-Punkt.
- Beide: Fehler, Warnungen, Teilbestände und Abbruchknöpfe sind nie versteckt.

## 12. Reihenfolge für TASK-0218 und betroffene Prüfungen

1. **Begriffe und Bausteine** (M8): `ControlButton`, Gerätemenü, Auswahl,
   Schalter, Statuszeile, Übertragungskarte – in `widgets.slint` und als
   Vue-Komponenten.
2. **Steuerleiste, Gerätemenüs, keine toten Knöpfe** (M5, M2, M4). Damit ist
   Hinweis 3 geschlossen.
3. **Lobby** (M3, S1).
4. **Statuszeile, Aufnahmezeit, Übertragung** (M6, M7, S12).
5. **Web-Gerüst** (M1) – beginnt parallel zu Schritt 1, weil es der größte
   Umbau ist.
6. Übrige Soll-Punkte, dann Kann.

Prüfungen, die an Beschriftungen und Aufbau hängen und mitgezogen werden
müssen: `scripts/studio-smoke.mjs` (Dialogtext „Aufnahmeordner wählen“,
`article`-Kachel, Reiter „Aufnahmen“, `aria-label` „Teilnehmer und
Übertragung“, „Aufnahmequalität“), die `native-*-web*.mjs`-Skripte mit
Web-Selektoren, `room_controls_tests.rs` (Erreichbarkeit von Aufnehmen und
Trennen von 256 bis 860 px), `examples/ui_smoke.rs`, die Ansichtsbilder aus
`examples/ui_perf_probe.rs`.

## 13. Offene Entscheidungen für Paul

Das Review trifft jeweils eine Annahme; keine der Fragen blockiert den Beginn.

- **E1 · Was bedeutet „stumm“?** Web: wirkt auch im Original. Slint: nur live.
  Annahme: Verhalten bleibt, die Beschriftung nennt die Geltung (G5). Soll es
  künftig in beiden dasselbe bedeuten?
- **E2 · Ton nach dem Beitritt.** Nativ heute immer aus. Annahme: bleibt so,
  wird aber deutlich gezeigt (S7). Alternative: Frage „Kopfhörer auf?“ in der
  Lobby; bei „Ja“ ist der Ton direkt an.
- **E3 · Web standardmäßig dunkel.** Annahme: ja, wie Slint und Riverside.
- **E4 · Auswahl gleich Freigabe.** Annahme: Die Auswahl eines Geräts aus der
  Liste (ohne Vorauswahl) gilt als ausdrückliche Freigabe und ersetzt
  „Verwenden“ (M3, G3).
