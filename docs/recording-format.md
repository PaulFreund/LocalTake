# Aufnahmeformat, Wiederherstellung und Übernahme

**Dateivertrag v1, implementierter Kern.** Die folgenden Regeln konkretisieren die Aufzeichnungssicherheit. Den Stand der praktischen Nachweise beschreibt [verification.md](verification.md). Die Laufzeitschemata in `packages/protocol/src/index.ts` sind für konkrete Feldnamen maßgeblich.

Die erste Implementierung rekonstruiert das Inventar bei jeder Archivprüfung direkt aus Dateien und Belegen; Fertige Exporte speichern zusätzlich ein Inventar und Prüfsummen in metadata/<participantId>.archive.json, damit Originalsegmente nach erfolgreicher Zuordnung entfernt werden können. Ein Neustart beginnt eine neue Aufnahme-ID. Geräte werden während einer Aufnahme nicht automatisch wiederangebunden; die bisherige Spur bleibt als Teilbestand erhalten. Rohdateien ohne gültigen Segmentbeleg bleiben erhalten. Nur ein vorher dauerhaft geschriebenes, passendes Schreibjournal erlaubt nach Größen-/Hashprüfung die Wiederherstellung des Segmentbelegs; ältere Dateien ohne Journal bleiben unbestätigt. Videoexport remuxt pro Epoche; WAV wird bei Samplelücken und vor 4 GiB geteilt. `timeline.json` liefert Clock-Abbildungen für nachgelagerten Schnitt, keine automatische Driftkorrektur.

## 1. Speicherort und Identitäten

Der native Windows-Suspend-Adapter fordert nach einer erfassten Systemunterbrechung
den geordneten Abschluss an. Bereits gespeicherte Originale und IDs bleiben erhalten;
laufende Takes werden Teilbestände. Eine Rückkehr startet keinen neuen Take und
ändert keine alte Zeitbasis. Bewusste Raum-Neuöffnung und neue Aufnahme sind getrennte
Aktionen. Callback und Raumkern können eine vom OS bereits unterbrochene Speicherung
nicht nachträglich garantieren. Der neue Hinweis im Raumzustand ist kein dauerhaftes
Systemereignisjournal und kein Nachweis des Flushs vor tatsächlichem Suspend.

Der native Profilbestand enthält zusätzlich eine getrennte Abschlussmeldung
unter `recording-completions/<Raumschlüssel>.json`: Version 1, Server-/Raumschlüssel,
Teilnehmer-ID und letzter finaler Take-Status mit höchstens 16 Quellen/64 KiB.
Nur nach tatsächlichem geordnetem Recorder-/Raumabbau gesichert; beim Neustart
nur für denselben aktuellen Koordinator-Take wiederholt. Die veränderliche
Profilmeldung ist kein Originalmanifest, keine frische Medienprüfung oder
Transferquittung. Sie verändert die unveränderlichen Originaldateien nicht.
Abbruch vor ihrer Speicherung und ungesicherte Medienenden bleiben gesonderte
Recovery-Grenzen.

Windows-Laufzeitprüfung vom 05.11.2026: acht synthetische Teilnehmeraufnahmen in
vier Neustartfällen bestätigen die exakte Wiederholung, Ersetzung ausschließlich
durch einen neuen finalen Take und bytegleiche Wiederholung ohne weiteren Take.
Eine falsch gebundene Historie bleibt erhalten und verhindert die Raumöffnung
vor den Medienadaptern. Die ursprünglichen Medien behalten Größe, Hash und
Änderungszeit. Unabhängiges Lesen von zwölf Teilnehmeraufnahmen einschließlich
Suspend-Regression prüfte 160 bekannte Originaldateien und 31 interne
Sequenzjournale, 31 Segmente sowie 1.812.528 PCM-Sampleframes. Die Journale sind
keine Medien oder Transferquittungen. Die gespeicherte Statusmeldung selbst
wird dadurch weiterhin nicht zur aktuellen Medienprüfung oder Empfangsquittung.

Der native lokale Import vollständiger Rohoriginale verwendet einen eigenen
unveränderlichen Beleg unter
`local/<recordingId>/<participantId>/metadata/imports/<Manifest-SHA256>.json`.
Er wird erst nach Flush/Rücklesen der Zielkopien und erneutem Quell-/Zielabgleich
geschrieben. Version 1 bindet volle Aufnahme-/Teilnehmer-ID, nativen
Quellfingerprint, Hash des deterministischen Deskriptormanifests und Datei-/Bytezahlen.
Es ist weder `completion.json` noch eine Netzwerk-ACK oder Löschberechtigung.
Eine Wiederholung prüft den noch vorhandenen Bestand frisch; der alte Beleg
allein ersetzt diese Prüfung nicht. Der erste Importumfang verlangt vollständige,
gültige Rohoriginale und bekannte Metadaten; abgeleitete Webarchive und Teilbestände
bleiben außerhalb dieses neuen Weges. Ihre bisherige Recovery bleibt erhalten.
Die Slint-Übernahme verwendet denselben Beleg ohne Formatänderung. Fortschritt
und Belegveröffentlichung allein sind noch kein UI-Abschluss: Der gemeinsame
Dateiauftrag hält Quelle, Ziel und Profil bis zum tatsächlichen Ende. Das Ergebnis
zeigt vollständige Identitäten, Umfang und Hashes; Fehler entfernen ältere
Erfolgsdetails. Die Quelle bleibt erhalten, auch nach bestätigter Übernahme.

Ein getrennt ausdrücklich aufgerufener Teilimport (`import_partial_originals`)
kopiert bestätigte Segmente samt gültigen bekannten Metadaten, jedoch keinen
Aufnahmeabschluss und keine unbestätigten Reste. Sein eigener Beleg liegt unter
`metadata/partial-imports/<Manifest-SHA256>.json`, Scope
`participant-originals-partial`, Version 1. Quelle und Ziel bleiben als unvollständig
ausgewiesen; Quell-/Zielfingerprints und deren beobachtete Hinweise sind getrennt.
Alle Originale und Reste bleiben in der Quelle. Spätere Vervollständigung benötigt
den authentischen Quellabschluss über den strengen Vollimport; der historische
Teilbeleg bleibt erhalten. Keine Netzwerk-ACK, Mitgliedschaft oder Originalfreigabe.
Die getrennte Slint-Aktion verwendet denselben Beleg ohne Formatänderung. Sie
zeigt volle IDs, beide Fingerprints/Hashes und die getrennten Quell-/Zielhinweise.
Quelle und Ziel bleiben Teilbestände; erst tatsächlicher Dateiarbeiterjoin liefert
den Erfolgspfad. Abbruch/Fehler/Quellwechsel erhalten Dateien und entfernen alte
Erfolgsdetails; eine späte Abbruchanforderung nimmt den veröffentlichten Beleg
nicht zurück.

Native Originalmasken (04.11.2026) ersetzen nur ausdrücklich gewählte Original-
Audio-/Kameraeingaben durch Stille/Schwarz. Sie erhalten Samples/Bildfolge und
Format, ändern vorhandene Dateien nicht und verbergen keine Eingabefehler.
Live und lokale Vorschau laufen unabhängig, Geräte bleiben offen. Der
Spurabschluss enthält bei Nutzung eine Warnung mit der Anzahl maskierter
zugelassener Eingaben (inklusive möglichem Vorlauf); dies ist keine separate
gesicherte Maskendauer und kein Ereignisprotokoll einzelner Umschaltungen.
Nach hartem Abbruch kann diese Abschlusswarnung fehlen; gesicherte Medien und
Teilbestand werden weiter normal geprüft. Maskeneinstellungen sind flüchtig.

Native Geräteersatzwahl im geöffneten Raum wird bei Prepare für den nächsten
Take gebunden. Eine spätere Auswahl ändert keine laufende Spur/Epoche und keine
bestehende Datei; sie gilt erst danach. Der nächste Take erhält seine eigenen
stabilen Aufnahme-/Spuridentitäten und das tatsächlich ausgehandelte Format.
Geräte-IDs bleiben flüchtig lokal. Generische Spurlabels und die gewählten
Originalmasken gelten weiter. Kein zeitlich nahtloser Geräteübergang behauptet.

Jeder Teilnehmer wählt vor der Aufnahme einen lokalen Ordner. Darin liegen alle für Wiederherstellung, Export und P2P-Übernahme benötigten Daten. Die alternative OPFS-Browserablage ist derzeit deaktiviert; ihr bestehender Dateivertrag unter `localtake-recordings` bleibt für vorhandene Bestände erhalten. Die UI setzt keinen zentralen Serverkatalog voraus. Browserdaten unterliegen Quoten und dem Löschen von Websitedaten.

```text
<gewaehlter-ordner>/
  temp/<recordingId>/<participantId>/  # Prüfaufnahmen, Aufräumen wird versucht
  local/<recordingId>/session.json     # Nur beim Host: Teilnehmer dieser Sitzung
  local/<recordingId>/<participantId>/ # Ausstehende Originale, ohne Ablaufdatum
    recording.json
    tracks/
      <trackId>/
        track.json
        <epochId>/
          epoch.json
          000000_0000000000us.pending.json # Web: Schreibabsicht, kein Segmentbeleg
          000000_0000000000us.mp4
          000000_0000000000us.segment.json
          000001_0002000000us.mp4
          000001_0002000000us.segment.json
      <audioTrackId>/
        track.json
        <epochId>/
          epoch.json
          000000_0000000000us.wav
          000000_0000000000us.segment.json
    events/                # Unveränderliche Ereignisbatches, z. B. Mute und Fehler
    clocks/                # Unveränderliche Messbatches und Zeitabbildungen
    completion.json        # Erst nach regulärem Abschluss des Teilnehmers
    metadata/transfers/    # Empfangsbestätigungen: Ziel-PC und Inventar-Hash
  <Raumname>/Aufnahme-<JJJJ-MM-TT_hh-mm-ss>-<recordingId-kurz>/
    <Teilnehmer>-video-<IDs>.mp4         # Alle Host- und Gastspuren direkt hier
    <Teilnehmer>-audio-<IDs>-001.wav
    metadata/
      session.json                     # Dateikatalog und fehlende Teilnehmer
      participants.json                # Hostmanifest für Wiederöffnung
      <participantId>.timeline.json
      <participantId>.export.json       # Größe und SHA-256 je 16-MiB-Block
      <participantId>.archive.json      # Inventar und Belege im Cutter-Ordner
      <participantId>-<Pfadhash>-*.json  # Alle ursprünglichen Metadatendateien
      <participantId>.transfer.json     # Beim Gast: bestätigter Masterempfang
```

Eine **Sitzung** ist ein Take: alles von „Aufnehmen“ bis „Stoppen“ in einem Raum, gemeinsam identifiziert durch die `recordingId`. Der Host schreibt dazu `session.json` (`sessionManifestSchema`: Startzeit, Raum, Teilnehmer mit Rolle sowie Endzustand und Bytezahl ihrer Aufnahme). Die Datei ist regenerierbare Übersicht, kein Beleg: Sie hält Teilnehmer sichtbar, deren Originale noch nicht angekommen sind, und ersetzt keine Teilnehmerordner. Der Sitzungsordner `<Raumname>/Aufnahme-…` enthält genau einen Take; sein `metadata/session.json` hat `formatVersion: 3` mit `sessionId` = `recordingId`. Ältere Exporte mit `formatVersion: 1` fassten noch einen ganzen Raum zusammen.

Die Zahlen sind illustrative Startzeiten. Kamera- und Audiosegmente müssen nicht exakt an derselben Mikrosekunde beginnen. Dateinamen tragen Sequenz und lokale Medienstartzeit; `epoch.json` beschreibt ihre Zeitbasis und enthält genügend Metadaten zur Rekonstruktion. Eine Epoche ändert sich bei Gerätewiederanbindung, Encoder-Neukonfiguration oder neuer Browser-Zeitbasis.

`track.json` beschreibt Quellentyp, lesbaren Namen, Track-ID und Kanalzuordnung. `epoch.json` enthält tatsächliches Aufnahmeprofil, Codec-/Containerparameter, Zeiteinheiten und Clock-Zuordnung. Metadaten werden vor dem ersten Mediensegment geschrieben und geschlossen. Neue Versionen erhalten neue IDs; alte werden nicht überschrieben.

Der optionale native Kernbaustein `originals` verwendet denselben Segmentvertrag
und zusätzliche lokale Verwaltungsdateien: `.uncommitted-<Zufall>.wav`/`.mp4`
mit zugehörigem `.pending.json` bindet unfertige Bytes an die vorhandenen IDs,
Sequenz und Startposition. `.sequence-<Sequenz>.json` reserviert nach geprüftem
Dateiabschluss endgültigen Namen, Größe, Hash und Segmentmetadaten ohne Ersetzen.
Diese Dateien sind keine Segment- oder Empfangsbelege; der Webscanner zählt sie
nicht als bestätigte Medien. Explizites natives `recover` kann einen fehlenden
Segmentbeleg anhand eines solchen Abschlusskandidaten und erneut geprüfter
Datei reparieren. Unfertige Container ohne Abschlusskandidat werden erhalten,
aber nicht automatisch zu Segmenten gemacht. Der native Kern prüft nun auch
`completion.json` gegen die gesicherten Spuren und den lokalen Aufnahmezeitraum.
Ohne gültigen Abschluss bleibt das Inventar unvollständig. Der separate native
Empfänger verwendet `.uncommitted-incoming-*.part` mit einem Journal für
abgebrochene Dateiübernahmen und `metadata/received/<Ziel-ID>-<Manifest-SHA256>.json`
als nach Dateirücklesen gespeicherten Inventarbeleg. `stored` bestätigt einzelne
Dateien; `complete` bestätigt die vollständige Byteübernahme. Ein partieller
Take wird dadurch nicht vollständig. Der Webgast erhält erst danach seinen
eigenen dauerhaften Transferbeleg und behält partielle Originale. Diese
Empfangsworker und Ablagewahl sind mit der nativen Raum-/Slint-Anwendung
verbunden. Nur der aktuell verbundene Host mit passender Empfangsziel-ID darf
für den aktuellen Raum und tatsächlichen Absender übernehmen. Prüftakes sowie
aktive Aufnahmen werden nicht übernommen. Dateinamen mit zehn oder zwölf
Mikrosekundenstellen werden passend zu Sequenz und Medienstart geprüft; die
Viersekundengrenze nativer Schreiber begrenzt den Leser nicht mehr.

Der native Gast sendet eigene verifizierte Bestände desselben Raums direkt über
RTC an den aktuell verbundenen, zur Übernahme bereiten Host. Aufnahme und aktive
gemeinsame Takes sperren den Versand. Das Manifest wird unter exklusiver
Aufnahmesperre frisch gehasht; jede Datei wird vor und nach dem blockweisen
Lesen erneut geprüft. Erst nach geordneten passenden `stored` und `complete`,
erneuter Quellprüfung und dauerhaftem Rücklesen wird unter
`metadata/transfers/<Ziel-ID>-<Manifest-SHA256>.json` ein unveränderlicher
Zielbeleg bestätigt. Derselbe Bestand wird diesem Ziel danach nicht erneut
angeboten. Geänderte Bestände oder andere Ziele benötigen eigene Belege.
Fehlt das letzte ACK, verwendet ein neues Angebot frisch geprüfte Zieldateien
wieder. Der native Sender löscht auch bestätigte und partielle Originale nicht.
Native synthetische Aufnahme-/Transfer- und Exportwege sind im unten verlinkten
Prüfstand getrennt von noch fehlender physischer Sensorabnahme beschrieben.
Gewöhnliches lokales
Dateisystem und Anbieteradapter sind getrennt zu betrachten. Umfang und
Prüfgrenzen stehen in [native-clients.md](native-clients.md).

Der native Kern kann einen Teilnehmer-Snapshot ausdrücklich in eine getrennte
Web-Archivwurzel veröffentlichen: flache Medien mit voller Teilnehmer-ID,
`metadata/<participantId>.timeline.json` im Webformat 1, bekannte Rohmetadaten und
native Exportprovenienz sowie `<participantId>.archive.json` mit explizitem
kanonischem Fingerprintprofil. Der Katalog wird erst nach Datei- und Quellrücklesen
ohne Ersetzen geschrieben. Das native Zwischenpaket unter
`localtake/native-exports/recording-<nativer Fingerprint>` bleibt erhalten und wird
vom Webscanner übersprungen. Gleicher Snapshot ist wiederholbar; veränderte
Snapshots/Dateien ergeben Konflikt statt Ersetzen. Keine Rawsegmentübernahme,
Sitzungsmitgliedschaft, Zustellungsbestätigung oder Originalfreigabe daraus.
Details und Grenzen in [native-clients.md](native-clients.md).

Der Slint-Auftrag „Für den Webclient exportieren“ verwendet den bestehenden
Dateibesitzer und die ausgewählten vollen IDs. Sein eigener Zielnamensraum ist
`Native-Archiv/Aufnahme-<UTC-Datum aus sessionStartedAt oder createdAt>-<ID-Präfix>`;
der CLI erlaubt weiterhin ausdrücklich gewählte Webpfade. Der relative UI-Pfad
und die zusätzliche Zwischenkopie sind sichtbar. Keine automatische Suche/
Zusammenführung anderer vorhandener Webpfade, keine neue Zeitzonenabhängigkeit.

Ein zusätzlicher nativer Kern-/CLI-Aufruf kann einen solchen Web-Snapshot mit
ausdrücklich gewählten noch vorhandenen lokalen Originalen vergleichen. Vollständige
IDs, native Inventarprojektion und neu aufgebaute bekannte Rohdateiliste müssen
übereinstimmen; Originalhashes werden zweimal gelesen, Web-Dateien und Quelle
erneut geprüft und die Katalogrohbytes gebunden. Beide Wurzeln bleiben gehalten,
auch wenn Quelle und Web-Dateien in einer Wurzel liegen. Keine Übernahme oder
Löschung daraus; Quellvollständigkeit bleibt von Ausgabemedienabdeckung,
Zustellung und Originalfreigabe getrennt. Slint verwendet dafür den ausdrücklich
gewählten Originalbestand, Export-/Webordner und angezeigten nativen UTC-Pfad.
Getrennte oder gleiche Wurzel werden bis zur tatsächlichen Rückkehr im gemeinsamen
Dateiauftrag gehalten. Erfolg erst nach echtem Join; Fehler/Abbruch, Aktualisierung
und Archivwechsel löschen alte Erfolgsdetails. Andere Webpfade bleiben über Kern/
CLI prüfbar; der bisherige reine Dateiprüfbericht behält seinen Umfang.

Ordnerhandles können in IndexedDB gemerkt werden. Ein erneut ausgewählter Aufnahmeordner bleibt aber auch ohne diesen Komfortzustand auswertbar.

Ein frischer Besucher mit Einladungslink sieht zuerst einen eigenen Namens-/Beitrittsdialog, auch auf kleinen Bildschirmen mit geschlossenem Einrichtungsmenü. Danach wird der native Aufnahmeordner freigegeben. Der Raumbeitritt setzt keine erfolgreiche Schreibprüfung voraus; Aufnahmebereitschaft und Dateiempfang bleiben bis zur erfolgreichen Speicher-/Quellenprüfung gesperrt. Eine gespeicherte Teilnehmeridentität wird beim Wiederöffnen weiterverwendet. Auch das Prüfen eines gespeicherten Ordners zeigt seinen Fortschritt im Dialog.

Die Schreibprüfung zeigt Ordneranlage, Dateisperre, Schreiben, Schließen, Rücklesen und Aufräumen getrennt mit der Laufzeit des aktuellen Schritts an. Zwei Schreib-/Lesetests prüfen den Segmentbelegpfad und den längeren Übertragungsbelegpfad; die Anzeige unterscheidet Test 1/2 und 2/2. Jeder einzelne Hintergrundaufruf hat 15 Sekunden Zeit; für den Schreib-/Leseteil gelten höchstens 90 Sekunden. Vorherige Ordneroperationen verbrauchen dadurch nicht das Zeitbudget eines späteren Schließaufrufs. Das anschließende optionale Aufräumen bekommt separat höchstens 15 Sekunden. Einzel- und Gesamtdauern stehen im Diagnosebericht. Gespeicherte Ordnerwahl und nichtinteraktive Berechtigungsabfragen sind auf drei Sekunden begrenzt. Das Merken ist optional: Scheitert es, bleibt ein erfolgreich schreib-/lesegeprüfter Ordner für den aktuellen Besuch nutzbar. Native Auswahl- und Berechtigungsdialoge bleiben ohne Zeitlimit unter Kontrolle des Benutzers. Verspätete Antworten einer abgebrochenen Prüfung aktivieren keine Ablage; nur der eigene, eindeutig benannte Prüfbestand wird aufgeräumt.

Schreiben, Schließen und Rücklesen mit Größen- und Hashvergleich müssen vollständig bestehen. Ein anschließend fehlgeschlagenes oder nicht antwortendes Entfernen der Testdateien erzeugt eine eigene sichtbare Warnung und sperrt den Ordner nicht. Ein Fehler beim Schreiben/Lesen wird sofort zurückgegeben und kann nicht durch einen weiteren Aufräumfehler verdeckt werden. Auch das Entfernen einer abgeschlossenen Kamera-/Mikrofon-Prüfaufnahme ist auf 15 Sekunden begrenzt und verändert kein erfolgreiches Prüfergebnis.

Nach einem Aufräumfehler teilen alle Ablagen derselben Ordnerfreigabe diesen Zustand: Weitere automatische Löschversuche für Prüfdateien und bereits gesicherte Originale sind bis zur nächsten Ordnerfreigabe bzw. zum nächsten Seitenbesuch pausiert. Ein verifizierter Export oder quittierter Transfer kann trotzdem abschließen; die lokalen Originale bleiben zusätzlich erhalten. Regelmäßige Gerätechecks und automatische Wiederholungen derselben Konfiguration werden pausiert, damit keine laufend neuen sechssekündigen Prüfaufnahmen entstehen. Nach einer Änderung oder einem neuen Take kann erneut geprüft werden. Die Warnung weist auf manuelles Aufräumen und erhaltene Testdaten unter `temp` hin. Damit ist keine funktionierende Löschberechtigung zugesichert.

Auf Android ist automatisches Aufräumen vorläufig von Anfang an pausiert, ohne einen nativen Löschaufruf auszulösen. Das ist ein vorsichtiger Workaround für gemeldete nicht antwortende Löschaufrufe und anschließende erneute Hänger beim Dateiabschluss; die konkrete Ursache im Android-Dateianbieter ist nicht nachgewiesen. Native Aufnahmeordner bleiben die Produktionsablage. Schreibprüfung und echte Medienprüfung bleiben erforderlich. Testdaten und quittierte Originale bleiben lokal; Originale erst nach bestätigter Übernahme manuell entfernen. Ausstehende und unvollständige Originale haben auf allen Plattformen kein automatisches Ablaufdatum.

Ein JavaScript-Zeitlimit kann die zugrunde liegende native Browseroperation nicht zuverlässig abbrechen. Nach einer fehlgeschlagenen Prüfung wartet die optionale Bereinigung deshalb zunächst auf tatsächlich beendete Dateioperationen. Die Pfadprüfung entfernt ausschließlich ihre bekannten Einträge von den Dateien bis zu den leeren Elternordnern, ohne rekursives `removeEntry`. Fremde Inhalte im Prüfpfad bleiben erhalten. Auch das Entfernen einer eigenen Medien-Prüfaufnahme erfolgt von unten nach oben und beendet weitere Löschaufrufe, sobald das Zeitbudget abgebrochen wurde. Ein weiterhin nicht beantwortetes Schließen bleibt ein blockierender Fehler; ein Browserneustart ist keine zugesicherte Behebung.

Hintergrundarbeit beim Archivscan, Transfer, Export und den Dateischritten der
Geräteprüfung endet für die Oberfläche nach 30 Sekunden ohne Speicherfortschritt.
Das ist eine Inaktivitätsfrist, kein Gesamtlimit für große Übertragungen oder
Exporte: Erfolgreiche Dateioperationen und gelesene/geschriebene Blöcke erneuern
die Frist. Passive Berechtigungsabfragen haben weiterhin drei Sekunden Zeit;
native Freigabedialoge liegen außerhalb dieser Hintergrundüberwachung.

Nach einem Timeout bleibt die ausgewählte Ablage bis zum tatsächlichen Ende der
nativen Operation gesperrt. Wiederholungen starten dort keine weiteren Aufrufe.
Auch Original- und Exportsperren bleiben für ausstehende native Arbeit erhalten;
ihre Freigabe wird abgewartet. Ein später erfolgreicher Dateiabschluss setzt
keinen abgebrochenen Ablauf fort, quittiert keinen Empfang und entfernt keine
Originale. Erst ein neuer, erneut prüfender Versuch kann abschließen. Dabei werden
auch native Promises berücksichtigt, deren aufrufender Schreibtest schon nach
seiner eigenen kürzeren Frist zurückgekehrt ist. Das optionale Entfernen bekannter
Prüfpfade bleibt davon ausgenommen: Ein Löschtimeout erzeugt weiter nur die
beschriebene Warnung und pausiert weitere automatische Bereinigung.

Erkannter Entzug der Ordnerfreigabe pausiert automatische Wartung,
Übernahmeversuche, Exporte und das Schreiben der Host-Teilnehmerübersicht.
Vorhandene Dateien und Identitäten bleiben maßgeblich; ein abgelehnter erneuter
Freigabeversuch aktiviert keine Ersatzablage. Nach erfolgreicher Freigabe werden
Ordner und Inventar erneut geprüft. Fehlgeschlagenes Speichern der
Teilnehmerübersicht unterdrückt keinen identischen neuen Versuch. Deren
Hintergrund-Schreiben verwendet ebenfalls die Inaktivitätsüberwachung.

### Netzunterbrechung und Neuladen

Der Produktionsclient enthält den Recorder-Worker direkt im geladenen Anwendungsbundle und lädt den Exportcode mit der Anwendung. Neue Gerätechecks und Aufnahmen benötigen dadurch keine später entfernte Worker-/Exportdatei einer älteren Serverversion. Ein Deployment lädt einen bereits laufenden Tab nicht automatisch neu. Ein zuvor geöffneter Client aus der Zeit vor dieser Korrektur benötigt einmaliges Neuladen, um dieses Verhalten zu übernehmen.

- **Netzverlust:** Die lokale Aufnahme hängt nicht von WSS oder WebRTC ab und läuft weiter, solange Tab, Geräte und Dateizugriff aktiv bleiben. Signalisierung verbindet sich mit begrenzter Rückoffzeit automatisch erneut; Live-/Dateikanäle werden wieder aufgebaut. Ein Host-Stopp kann einen getrennten Teilnehmer erst nach Wiederverbindung erreichen. Bei längerem Ausfall kann dieser lokal stoppen.
- **Neuladen während Aufnahme:** Die Encoder-/Capture-Instanzen dieses Tabs enden. **Ein Reload garantiert keinen regulären Abschluss des offenen Segments.** Bereits abgeschlossene und quittierte Segmente bleiben erhalten, ein noch ungesicherter Schluss kann verloren gehen. Ein neuer Tab ohne eigenen Recorder meldet einen zuvor laufenden Status als `partial`, damit der Host beim gemeinsamen Stopp nicht auf einen beendeten Recorder wartet. Die ursprüngliche Ablage kann beim Wiederöffnen auch während des laufenden Takes wieder freigegeben werden; ein Wechsel einer bereits aktiven Ablage bleibt gesperrt. Ohne gültigen Abschlussbeleg wird der Bestand als unvollständig erkannt. Die laufende Aufnahme wird nach einem Reload nicht automatisch unter derselben ID weitergeführt; für weitere gemeinsame Aufnahme einen neuen Take starten.
- **Neuladen während Übertragung:** Denselben Raum mit gespeicherter Teilnehmeridentität im selben Browserprofil öffnen und denselben Ordner erneut freigeben. Sender und Host müssen gleichzeitig verfügbar sein. Inventar, Prüfsummen und Empfangsbelege vermeiden das erneute Senden bestätigter Segmente; ein nur teilweise empfangenes Segment wird vollständig wiederholt.
- **Mehrere Tabs:** Eine Web-Locks-Sperre schützt jede Raum-/Teilnehmeridentität innerhalb desselben Browserprofils. Ein zweiter Tab zeigt einen Konflikt, statt die Verbindung eines noch aufnehmenden Tabs zu ersetzen. Nach Schließen/Abbruch des ersten Tabs kann derselbe Zugang erneut verwendet werden. Ein erneuter Beitritt im selben Tab wartet auf die tatsächlich beendete eigene Sperre; Verlassen während dieser Wartezeit bricht den Beitritt ab. Profile, Browser und Geräte haben getrennte Sperrbereiche; Zugangstokens deshalb nicht in andere Profile kopieren. Die Recordersperre bleibt zusätzlich bestehen. Siehe [Web Locks](https://www.w3.org/TR/web-locks/).
- **Veraltete Transportverbindung:** Eine unbeantwortete Anmeldung wird nach 15 Sekunden erneut versucht. Bei ausbleibenden Nachrichten über mindestens 20 Sekunden wird der Socket ersetzt; Rückkehr in den Vordergrund, `pageshow` und `online` prüfen ihn ebenfalls. Die Teilnehmeridentität und ein tatsächlich laufender Recorder bleiben bestehen. Alte Socket- und DataChannel-Ereignisse verändern keine neue Verbindung.
- **Koordinator verliert den Take:** Nach einem Neustart enthält der Koordinator keine Take-Historie. Ein noch aufnehmender Client schließt beim Wiederanmelden seinen verwaisten Take lokal ab; der gleiche Take und seine Originale bleiben auffindbar und übertragbar. Jeder Teilnehmer muss selbst wieder verbunden sein, bevor dieser Abschluss erfolgt. Weitere Aufnahme beginnt mit neuer Take-ID. Das ist keine unterbrechungsfreie gemeinsame Aufzeichnung über einen Koordinatorneustart.
- **Unterbrochener Abschluss:** Ein leeres oder ungültiges `completion.json` kann nach einem abgebrochenen Schließen zurückbleiben. Das blockiert die Übernahme bestätigter Segmente nicht; der ungültige Beleg bleibt lokal erhalten und wird nicht als Abschluss gesendet. Der Bestand bleibt unvollständig. Ein Stop wartet für ausstehende Ereignis-/Clockjobs und den Abschlussbeleg jeweils höchstens 30 Sekunden; ein hängender Metadatenaufruf kann keinen unbegrenzt wartenden Stop mehr verursachen. Ein vollständiger gespeicherter Status folgt erst auf das bestätigte Abschluss-Schreiben.
- **Lokaler Export eines Gasts:** Ein eigener Cutter-Export bestätigt keine Übernahme durch den Host. Der Gast behält dafür seine Originalsegmente bis zum passenden Hostbeleg. Nach Wiederöffnung können diese Originale trotz vorhandenem lokalem Export gesendet werden. Archiv und passender Transferbeleg werden in einem Bibliothekseintrag zusammengeführt; der lokale Gast-Export bleibt erneut zugänglich.

Diese Wiederübernahme gilt auch für einen unterbrochenen Take ohne `completion.json`: Nur verifizierte Segmente werden gesendet, der Bestand bleibt als unvollständig gekennzeichnet. Spur-/Epochenmetadaten, Segmentbelege mit Medienzeiten und Audio-Samplepositionen sowie gespeicherte Clock-Abbildungen gehören zur Übertragung. Der Export legt die erhaltenen Zeitinformationen unter `metadata/<participantId>.timeline.json` und den kopierten Originalmetadaten ab. Die Dateien beginnen jeweils bei Null; ein gewöhnlicher Import in ein Schnittprogramm platziert sie nicht automatisch auf einer gemeinsamen Timeline. Eingangs-/Kameralatenz ist nicht kalibriert, Driftkorrektur und ein automatischer Schnittprogramm-Import sind nicht implementiert. Gespeicherte Clock-Ungewissheit und tatsächliche Aufzeichnungslücken bleiben maßgeblich. Beim Wiederöffnen denselben Browser und dasselbe Profil mit der gespeicherten Teilnehmeridentität verwenden. Konkrete Nachweise und noch offene Fälle stehen in der [Wiederaufnahmematrix](recovery-matrix.md).

Leere, abgeschnittene oder schemawidrige Dateien unter `clocks/` und `events/`
machen einen Bestand unvollständig, sperren aber seine bestätigten Medien nicht.
Clock-ID und Dateiname müssen übereinstimmen; Ereignisse brauchen mindestens
einen Typ und einen endlichen lokalen Zeitstempel. Der Transfer erhält auch die
beschädigten Zusatzdateien byte- und hashgetreu als Fehlernachweis. Nur für diese
beiden Zusatzpfade sind Null-Byte-Dateieinträge erlaubt; Medien, Identitäts- und
Segmentbelege bleiben strikt nichtleer. Ältere Empfänger können solche leeren
Zusatzdateien ablehnen; für diesen Wiederherstellungsfall beide Clients auf
denselben Stand bringen. Vorhandene nichtleere Dateien werden auch durch leere
Fehlernachweise niemals überschrieben.

Der Export stellt gültige Zusatzmetadaten unter `auxiliary` bereit und nennt
unbrauchbare Zusatzdateien getrennt mit Pfad und Grund unter `auxiliaryIssues`
in der Timeline. Nichtleere beschädigte Originalmetadaten werden zusätzlich
unverändert kopiert. Unvollständige Originalordner einschließlich leerer Reste
bleiben erhalten; ein Export oder Transfer macht daraus keinen vollständigen
Take. Neu festgestellte Metadatenfehler erfordern eine erneute Bestandsprüfung,
bevor ein zuvor als vollständig eingestufter Bestand übertragen/exportiert wird.

Die Transferhistorie im Arbeitsspeicher verwirft bei 80 Einträgen abgeschlossene
und fehlgeschlagene Versuche auf Sender und Empfänger. Laufende Angebote und
Übernahmen bleiben erhalten; höchstens 100 laufende Transfers insgesamt und
drei offene Empfangsangebote je Gegenstelle sind zulässig. Die Dateien und
dauerhaften Quittungen bestimmen die Wiederaufnahme, nicht diese UI-Historie.

Beim erneuten Export müssen sowohl der Exportmarker mit seinen Dateibelegen
als auch die Timeline gültig sein. Aufnahme-/Teilnehmer-ID, Vollständigkeitsstatus
und Ausgabedateien müssen passen. Ein leeres oder abgeschnittenes Export-/Timeline-
JSON nach unterbrochenem Schreiben wird aus den bestätigten Originalen neu
aufgebaut; ein Berechtigungs- oder Lesefehler wird weiter gemeldet. Ein intakter
Export wird nach Prüfung ohne erneutes Remuxen wiederverwendet.
Ist nur der Exportmarker beschädigt und sind die Rohsegmente bereits bereinigt,
können die unabhängigen Archivbelege den Marker nach Medien-/Timelineprüfung
erneuern. Eine neu aufgebaute Timeline erhält im Archivkatalog stets ihren
aktuellen Hash vor einer möglichen Bereinigung der Originale.

Neue Web-Archivkataloge (weiterhin `formatVersion: 1`) enthalten zusätzlich
`fingerprintProfile: "json-canonical-ordinal-v1"`. Die Hashhülle enthält recording,
tracks, segments, complete, issues und warnings (fehlend/null wird `[]`);
coverageVerified und zusätzliche Inventarfelder gehören nicht dazu. tracks werden
nach epochId, segments nach trackId/epochId/dezimaler Sequenz als String ordinal
sortiert. Alle Objektschlüssel der Hülle und ihrer Unterobjekte verwenden die
UTF-16-Codeeinheitenordnung, einschließlich numerisch aussehender Schlüssel.
Arrays bleiben sonst unverändert; endliche Zahlen und Unicode-Strings verwenden
die JavaScript-JSON-Darstellung, ohne Unicode-Normalisierung. SHA256 über UTF-8
bildet den Fingerprint. Keine Abhängigkeit von Browsersprache oder Property-
Einfügereihenfolge. Sortier-UUIDs sind kanonisch kleingeschrieben.

Ein fehlendes Profilfeld bezeichnet unverändert das bisherige Verfahren aus
JSON.stringify mit Einfügereihenfolge/Integerindex-Schlüsseln und localeCompare.
Wiederholte alte Archive behalten dieses Verfahren. Unbekannte oder null-Profile
werden abgewiesen. Neue Archivkataloge verwenden das explizite Profil; bestehende
Exportmarker und P2P-Transferquittungen behalten ihre bisherige Hashprojektion.
Ältere Anwendungsversionen ohne Profilunterstützung können neue Belege ablehnen;
für diese Belege die Leser aktualisieren. Medien-/Metadatendateien bleiben erhalten.
Profilübergreifende Archiv-/Transferbelege eines unveränderten Bestands ergeben
weiterhin einen Bibliothekseintrag. Der gesamte geschriebene Katalog wird
zurückgelesen und gegen das geplante JSON verglichen.

Die neue Projektion orientiert sich bei Schlüsselordnung/Primitiven an
[RFC 8785](https://www.rfc-editor.org/rfc/rfc8785.html), ist aber ein LocalTake-
Inventarprofil mit JSON-Lesesemantik für doppelte Schlüssel. Web-Budgets:
4.000.000 Werte bzw. unmittelbare Containereinträge, 32 Ebenen, 256 MiB UTF-8-
Hashdaten. Native prüft nur den begrenzten Teilumfang aus
[native-clients.md](native-clients.md). Die Hashübereinstimmung allein bestätigt
keine Medienabdeckung, Authentifizierung, Zustellung oder neue Originalfreigabe.

Gespeicherte Clock-Abbildungen beziehen sich auf die angegebene Serverepoche. Die interne Zeitfortsetzung eines Tabs über einen Koordinatorneustart wird vom gespeicherten Offset abgezogen, damit ein weiter geöffneter und ein frisch geöffneter Tab dieselbe Serverreferenz beschreiben. Diese Korrektur gilt für neu geschriebene Metadaten; vorhandene Dateien werden dadurch nicht rückwirkend umgeschrieben.

Browser- oder Betriebssystem-Suspendierung ist von einem reinen Netzausfall zu unterscheiden: Auf Mobilgeräten können Hintergrundseiten angehalten oder beendet werden. Die Seite für Aufnahmen im Vordergrund und das Gerät wach halten; ein Wake Lock ist keine Garantie gegen einen Prozessabbruch. Siehe [Chromium Page Lifecycle](https://developer.chrome.com/docs/web-platform/page-lifecycle-api).

## 2. Vollständige kurze Dateien

### Video

Zieldauer eines Segments: etwa **2 Sekunden**. Der Capture-Stream und der Encoder laufen kontinuierlich. Am vorgesehenen Übergang wird ein Keyframe angefordert; erst ein tatsächlich als unabhängig dekodierbar erkannter Paketanfang eröffnet das nächste Segment. Das vorherige Segment enthält alle davorliegenden vollständigen Frames. Ein Stop finalisiert auch ein kürzeres letztes Segment.

Jedes MP4-Segment enthält seine eigenen erforderlichen Container- und Codecinformationen. Seine internen Zeitstempel beginnen lokal bei null; die Abbildung auf die Aufnahmezeit steht im Segmentbeleg. Ein Encoderwechsel erzeugt eine neue Epoche. Der Recorder beginnt nicht jede zweite Sekunde mit einem neuen `getUserMedia()` oder einem Stop/Start des Encoders.

Ein Muxer schreibt eine vollständige kleine Datei und finalisiert sie vor der Speicherbestätigung. Bei einem Stream-Target müssen Bytepositionen berücksichtigt werden; ein Muxer kann frühere Headerbereiche nachträglich ändern. Einfaches Aneinanderhängen beliebiger ausgegebener Puffer ist dann falsch. [Mediabunny: Writing media files](https://mediabunny.dev/guide/writing-media-files)

Decoder-Reihenfolge, Zeitstempel und Keyframe-Verhalten des gewählten H.264-Profils sind Abnahmekriterien. Der erste Vorversuch wählt ein Profil ohne ungeprüfte Frame-Umsortierung. Wird die Segmentfrist nicht eingehalten, meldet die Anwendung den wachsenden ungesicherten Abschnitt. Es gibt keinen stillen Wechsel zu einer weniger sicheren Aufnahmevariante.

### Audio

Vor dem Anbinden der Aufnahmequellen prüft ein stummer AudioWorklet 100 ms zusammenhängende Renderzeit. Ein Zeitsprung setzt dieses Bereitschaftsintervall zurück; nach drei Sekunden ohne Bereitschaft scheitert die Vorbereitung sichtbar. Dieser Vorlauf gehört zur Initialisierung, nicht zu den aufgenommenen Samples. Die Zeitanker der eigentlichen Spuren werden danach bestimmt.

Jeder `process()`-Aufruf liefert einen neuen Renderblock. Ein wiederholter oder rückläufiger `currentFrame` ist kein Beweis für doppelte PCM-Samples: Chromium kann die Aktualisierung dieses globalen Zeitstempels bei belegtem Graph-Lock auslassen. Der Recorder erhält alle gelieferten Samples und zählt mit der tatsächlichen Renderblockgröße monoton weiter, bis die Browserzeitbasis wieder aufgeholt hat. Ein Vorwärtssprung über diesen Zähler hinaus erzeugt weiterhin eine explizite Lücke und getrennte WAV-Abschnitte. Liegt die Browserzeitbasis mehr als eine Sekunde zurück, stoppt die Spur mit erhaltenen Segmenten; hat sie beim Stopp noch nicht aufgeholt, erscheint ein Synchronisationshinweis.

Das Ereignis `audio-timing` unterscheidet `gaps` und defensiv ausgelassene `overlaps` von `clockCorrections`. Letzteres zählt Renderaufrufe mit korrigierter Zeitbasis, ohne PCM zu entfernen. `maxClockLagFrames` nennt den maximalen Rückstand, `unrecoveredClockLagFrames` den Rest beim Stopp. `firstCorrectedSample` und `lastCorrectedSample` sind Positionen relativ zum Beginn der Spur. Ein vollständig aufgeholter Zeitstempel erzeugt allein keine Warnung über fehlende Audiosamples. Diese Korrektur kalibriert keine Mikrofon-/Kameralatenz und stellt bereits verlorene Samples älterer Aufnahmen nicht wieder her. Timinghinweise stehen getrennt von beschädigten/unvollständigen Speicherbeständen in den Metadaten.

Separate WAV-Dateien je Mikrofonspur, ebenfalls etwa 2 Sekunden lang. Gespeichert wird PCM Float32 in der tatsächlich verwendeten Sample-Rate und Kanalzahl. Der Segmentbeleg trägt den absoluten ersten Sampleindex dieser Spur und die Sampleanzahl; aufeinanderfolgende Segmente müssen ohne fehlende oder doppelte Samples anschließen, außer eine explizite Lücke ist dokumentiert.

WAV-Segmente bleiben klein. Beim Export langer Spuren muss die RIFF-Größengrenze berücksichtigt werden: vor 4 GiB in mehrere zusammengehörige WAV-Dateien teilen; RF64 ist eine spätere Option. Eine stundenlange Aufnahme wird niemals vollständig in einen Browser-Blob geladen.

### Begrenzter Arbeitsspeicher

Encoder-, Audio- und Schreibwarteschlangen erhalten feste Obergrenzen und sichtbare Laufzeitmetriken. Je Spur dürfen höchstens das offene Segment und ein begrenzter Schreibpuffer ausstehen. Der Starttest muss zusätzlich ein absolutes Bytebudget festlegen. Bei Überschreitung wird nicht unbegrenzt RAM nachgekauft: Der Recorder meldet den Fehler, verwirft keinen Bestand und beendet nötigenfalls die betroffene Spur kontrolliert.

## 3. Wann ein Segment als gesichert zählt

Ein vom Browser erzeugter Frame, ein Muxer-Callback und ein erfolgreiches `write()` sind noch kein Speicherbeleg. Bei der File System Access API werden Änderungen erst mit dem Schließen des Schreibstreams übernommen. [Chrome: File System Access](https://developer.chrome.com/docs/capabilities/web-apis/file-system-access)

Vorgesehene Reihenfolge pro Segment:

1. Container vollständig finalisieren; Sequenz, Zeitspanne und erwartete Bytezahl bestimmen.
2. Medien unter einem neuen, eindeutigen Namen schreiben und den Stream erfolgreich schließen.
3. Datei zurücklesen, Größe prüfen und SHA-256 über die geschriebenen Bytes bilden; mit dem beim Schreiben ermittelten Hash vergleichen. Bei vorübergehend ungültigem File-Snapshot wird mit neuem Handle/File bis zu dreimal nach 25/75/200 ms erneut gelesen; dies erlaubt kein Überschreiben bestehender Originale.
4. Alle referenzierten Spur-/Clock-Metadaten sowie den Segmentbeleg einschließlich Zeitdaten, Bytezahl und Hash schreiben und schließen.
5. Erst jetzt den Zähler „lokal gesichert“ erhöhen und das Segment für eine Übernahme freigeben.

Ein Snapshot des Gesamtinventars ist nur ein Beschleuniger. Medien, Spurmetadaten und Segmentbelege sind die wiederherstellbare Grundlage. Ein defekter letzter Snapshot darf den Bestand nicht unzugänglich machen. Der Readback kostet zusätzliche Datenträgerbandbreite und wird im Mehrquellen-Lasttest mitgemessen.

**Verlustfenster:** Ziel im freigegebenen Normalprofil sind etwa 2 Sekunden offenes Material zuzüglich einer kurzen Schreib-/Prüfzeit. Mehr als 4 Sekunden unbestätigte Medienzeit pro laufender Spur sind ein Fehlerzustand. Diese Werte sind zu messende Ziele, keine Garantie bei Betriebssystemstillstand, Stromverlust oder Defekten. `close()` und Readback ersetzen keine physische Garantie des Datenträgers.

Ein Browserabbruch kann das offene Segment sowie noch nicht abgeschlossene Schreibvorgänge verlieren. Bereits bestätigte Segmente müssen nach Wiederöffnung vollständig dekodierbar sein. Die UI zeigt daher stets getrennt aufgenommene und bestätigte Dauer an.

## 4. Inhalt eines Segmentbelegs

| Feld                                                 | Bedeutung                                                                 |
| ---------------------------------------------------- | ------------------------------------------------------------------------- |
| `formatVersion`                                      | Version dieses lokalen Datenvertrags                                      |
| `recordingId`, `participantId`, `trackId`, `epochId` | Eindeutige Zuordnung                                                      |
| `sequence`, `fileName`, `byteLength`, `sha256`       | Inventar und Integritätsprüfung                                           |
| `mediaStartUs`, `mediaDurationUs`                    | Lokale Medienzeit innerhalb der beschriebenen Epoche; ganze Mikrosekunden |
| `sampleStart`, `sampleCount`, `sampleRate`           | Bei Audio: maßgebliche Samplepositionen                                   |
| `frameCount`, `firstFrameIsKey`                      | Bei Video: Zähler und geprüfter Segmentanfang                             |
| `clockMappingId`                                     | Zugehörige Abbildung auf die gemeinsame Aufnahmezeit                      |
| `settingsRef`                                        | Unveränderliche Parameter dieser Spur-Epoche                              |
| `gaps`, `events`                                     | Fehler, Mute-/Schwarzbereiche, fehlende Medienzeit                        |

Das vollständige Typ-/Validierungsschema entsteht im Vorversuch zusammen mit realen Testdateien. Große Zähler werden als sichere Integer oder dezimale Strings mit ausdrücklich festgelegter Darstellung gespeichert. Hashes beziehen sich auf die fertigen Dateibytes, nicht auf dekodierte Frames.

## 5. Recovery

Beim Öffnen eines vorhandenen Ordners:

1. Metadatenversionen prüfen und Tracks/Epochen erfassen.
2. Segmentbelege lesen und referenzierte Dateien gegen Größe und Hash prüfen.
3. Fehlende Sequenzen, Zeitlücken und fehlenden regulären Abschluss sichtbar markieren.
4. Dateien ohne Beleg als **unbestätigt** behandeln. Sie dürfen nach vollständiger Container-/Decodierprüfung und rekonstruierbaren Zeitdaten gerettet werden; sonst bleiben sie als unklarer Bestand erhalten.
5. Ein neues Inventar erzeugen. Alte Dateien und Metadaten werden nicht automatisch gelöscht oder ersetzt.

Fehlt nur `completion.json`, lautet das Ergebnis „abgebrochene Aufnahme mit geretteten Spuren“, nicht „keine Aufnahme“. Ein gesicherter Teilbestand darf unabhängig von defekten Folgesegmenten exportiert werden. Fehlende Intervalle bleiben in `timeline.json` erkennbar.

Ein bereits gestarteter Recorder mit Fehlerstatus bekommt sofort seinen
quellenspezifischen Stopauftrag. Er darf seine wartenden Schreibjobs abarbeiten;
erst nach `finished` wird sein Worker beendet und sein Audio-Graph getrennt und
entsorgt. Ein fataler Workerfehler beziehungsweise die bestehende Abschlussfrist
endet mit Teilstatus und Ressourcenfreigabe. Cleanup ist wiederholbar. Die übrigen
Recorder laufen weiter; die gemeinsam für Livevideo/-audio benutzten Capture-
Tracks werden dadurch nicht gestoppt. Abschlussbeleg und Originalsperren gehören
weiterhin zur gesamten Sitzung. Eine ausgefallene Quelle wird nicht als
lückenlos aufgezeichnet ausgegeben und nicht heimlich neu gestartet.

Der native Windows-Liveeingang zwischen Takes erzeugt keine Aufnahme-ID,
Originalspur, Segmentdatei oder Abschlussmetadaten. Er besitzt nur flüchtige
PCM-/Opus- beziehungsweise NV12-/H.264-/Vorschaupuffer. Der erste ausdrücklich
freigegebene Kameraeingang nutzt zwischen Takes direktes NV12 mit 720p30,
getrennt vom unveränderten Originalprofil. Vor einem Prepare schließt und joint der Raumadapter diesen
Eingang, bevor die Originalquelle mit dem echten gemessenen Take gestartet wird.
Nach dessen Abschluss kann die ausdrücklich gewählte Livefreigabe den Eingang
erneut öffnen. Pause zwischen Takes schließt ihn; Pause während einer Aufnahme
betrifft nur den Liveabzweig. Keiner dieser Livezustände ist ein Persistenz-,
Transfer-, Vollständigkeits- oder Freigabebeleg für Originale. Die hörbare/sichtbare
Unterbrechung an Takegrenzen bleibt ausgewiesen. Livekamera-Pause beendet zwischen
Takes auch die zugeordnete Vorschau; während einer Aufnahme bleibt deren separate
Vorschau aktiv. Eine eigene, zunächst ausgeschaltete lokale
Freigabe erlaubt die Vorschau auch ohne Liveversand/RTC-Sendefähigkeit und ohne
Liveencoder. Live und lokale Ansicht teilen dann genau einen gewählten Eingang.
Zwischen Takes schließen Wechsel der Freigaben und reine Vorschaupause diesen
Eingang vor neuer Öffnung tatsächlich; Umschaltunterbrechungen bleiben sichtbar.
Physische Audio-/Sensor-/Lifecycleabnahme bleibt offen.

## 6. P2P-Übernahme

Der Host ist der Sammler. Jeder Gast bietet seine Aufnahmen aus dem aktuellen Raum nach dem Stopp automatisch an; der Host nimmt Angebote nur vom jeweiligen Aufnahmeeigentümer aus diesem Raum an. Eine manuelle Einzel-Freigabe gibt es nicht mehr. Vollständige lokale Originalsegmente bleiben bis zur bestätigten Übernahme beziehungsweise zum verifizierten Export erhalten und werden dann bereinigt. Ausstehende und unvollständige Originale haben kein automatisches Ablaufdatum; fertige Exporte bleiben erhalten. Alter allein ist kein Übernahmebeleg.

Ein zuverlässiger, geordneter RTCDataChannel transportiert die Dateiblöcke. Ein zweiter kleiner Kanal führt Inventar- und Kontrollnachrichten. Die vorhandene Peer-Verbindung wird genutzt, sobald die Aufnahme/Liveunterhaltung die Übernahme zulässt. DataChannels übertragen beliebige Anwendungsdaten zwischen Browsern. [WebRTC: Data channels](https://webrtc.org/getting-started/data-channels)

Vorgesehener Ablauf:

```text
Eigentuemer -> Sammler: OFFER (freigegebene Aufnahme, Inventar, Version)
Sammler -> Eigentuemer: WANT (fehlende oder beschaedigte Segment-IDs)
Eigentuemer -> Sammler: BEGIN, DATA*, END (ein Segment)
Sammler: Datei schliessen, zuruecklesen, Hash pruefen, Beleg speichern
Sammler -> Eigentuemer: STORED (Segment-ID, Bytezahl, SHA-256)
... wiederholen ...
Sammler: erwartetes Inventar vollstaendig vergleichen
Sammler -> Eigentuemer: COMPLETE (Inventarversion und vollstaendige Bestaetigung)
```

`send()` oder ein leeres Sendepuffer ist keine Empfangsbestätigung. `STORED` erfolgt erst nach lokalem Commit beim Sammler. Ein verlorenes ACK führt höchstens zu einer erneuten Inventarprüfung oder identischen Kopie; gleiche IDs mit anderem Hash gelten als Konflikt und überschreiben nichts.

Ein leerer, abgeschnittener oder schemawidriger lokaler Transferbeleg bestätigt
keine Hostübernahme. Nach einer frischen, vollständig geprüften Hostbestätigung
kann der Gast diesen redundanten Beleg neu schreiben und zurücklesen. Ziel,
Aufnahme, Eigentümer und Inventarfingerprint müssen passen; erst danach darf
der Transferkatalog die Originalbereinigung erlauben. Ein bereits gültiger
identischer Beleg wird unverändert wiederverwendet. Der Host prüft beim Retry
seine vorhandenen Dateien; identische Medien müssen nicht erneut gesendet werden.

Eine DataChannel-Nachricht enthält zunächst höchstens 16 KiB einschließlich Protokollheader, zusätzlich begrenzt durch die ausgehandelte maximale Nachrichtengröße. `bufferedAmount`/`bufferedamountlow` und ein begrenztes Sendefenster verhindern einen unbeschränkten Stau. Nur ein Segment und zunächst nur ein Sender werden beim Sammler gleichzeitig übertragen. Niedrigere Latenz wird durch Pausieren des Transfers geschützt, nicht durch Annahmen über eine verlässlich niedrige Netzpriorität des Kanals.

Nach Abbruch vergleichen beide Seiten erneut ihr dauerhaftes Inventar. Bereits bestätigte Segmente entfallen; ein teilweise empfangenes Segment wird vollständig erneut übertragen. Wiederaufnahme innerhalb eines Segments ist für den MVP unnötig. Das begrenzt Protokollaufwand und Wiederholungsmenge.

Sender und Empfänger müssen gleichzeitig online sein und die betreffenden Ordner wieder freigeben können. Zur automatischen Wiederaufnahme öffnen beide denselben Raum mit ihren gespeicherten Teilnehmeridentitäten. Die Übernahme ist an Raum, Eigentümer und Host gebunden und benötigt keine noch lebende alte Peer-Verbindung.

## 7. Export und zeitliche Ausrichtung

Das ursprüngliche Segmentpaket kann unmittelbar kopiert und gesichert werden. Der reguläre Export erstellt zusätzlich:

- Eine Video-MP4 je Kameraspur und kompatibler Epoche, möglichst durch Remuxing ohne Neukodierung.
- Eine oder mehrere zusammengehörige WAV-Dateien je Mikrofonspur.
- `timeline.json` mit Startversätzen, Clock-Abbildungen, Drift, Mute-Intervallen, Lücken und Unsicherheit.
- Einen Vollständigkeitsbericht pro Teilnehmer und Quelle.

Bei veränderten Codecs, Auflösungen oder anderen inkompatiblen Parametern entstehen separate Dateien mit klarer Zuordnung. MP4- oder WAV-Dateien werden nicht durch binäre Dateikonkatenation „zusammengefügt“. Das Zusammenführen erfolgt mit Containerkenntnis und begrenztem Speicherbedarf. Die Ausgangssegmente bleiben unverändert.

Eine gemeinsame Zeitachse im Metadatenexport bedeutet noch keine fertig gemischte, framegenau ausgerichtete Multicam-Datei. Automatisches Nachkorrigieren, Schnittprojekt-Export und ein fertiger Programmmix sind spätere Erweiterungen. Für den MVP müssen Originalspuren vollständig downloadbar und ihre gemessenen zeitlichen Beziehungen nachvollziehbar sein.

## 8. Größenordnung

Dezimale Näherungswerte, ohne Containeroverhead:

```text
Video: GB pro Stunde = Mbit/s × 0,45
Audio: Byte/s        = Sample-Rate × Kanaele × Byte je Sample
Transferzeit         = Gesamtbits / nutzbarer Uebertragungsrate
```

Zwei Kameras mit je 50 Mbit/s ergeben etwa 45 GB/h. Zwei Mono-Mikrofone mit 48 kHz Float32 addieren etwa 1,38 GB/h. Mit 20 % Reserve sind rund **56 GB pro Stunde und Teilnehmer** zu planen. Auf einem nutzbaren Upload von 20 Mbit/s braucht diese Stunde Originalmaterial theoretisch etwa **5,2 Stunden** zur Übernahme, praktisch länger.

Diese Kosten entstehen durch die Originalqualität. Die Anwendung zeigt Restmenge und Fortschritt an und erlaubt eine spätere Fortsetzung; sie verspricht keinen sofortigen Download mehrstündiger Mehrkamera-Aufnahmen.

### Web: gespeicherte Schreibabsicht vor jedem Segment (08.11.2026)

LocalStore.commit schreibt vor der Mediendatei einen kleinen unveränderlichen
<Sequenz>_<Start>us.pending.json mit dem vollständigen Segment-v1-Datensatz.
Er enthält IDs, Clock-Zuordnung, Zeit/Sample-/Frameangaben, erwartete Größe und
SHA-256. Erst danach folgen Medienclose/Zurücklesen und .segment.json. Das lokale
Journal bleibt auch nach Erfolg erhalten; dafür gibt es keinen zusätzlichen
Löschaufruf. Es ist allein weder Segmentbeleg noch Transfer-/Aufnahmeabschluss.
Alte Clients können die zusätzliche Datei ignorieren; der übertragene Segment-
und Katalogvertrag bleibt unverändert.

Ein Scan kann eine fehlende oder leere .segment.json aus einem passenden Journal
wiederherstellen. Er prüft Aufnahme, Teilnehmer, Spur, Epoche, Clock, Sequenz,
Dateiname/Startzeit und Medientyp sowie frisch gelesene Größe und SHA-256.
Journaldaten sind vor dem Lesen auf 64 KiB begrenzt. Derselbe Web-Lock schützt
Commit und Reparatur; ein Scan überspringt einen laufenden Commit ohne zu warten.
Die zusätzliche Dateisperre für unveränderliches Schreiben bleibt erhalten.
Nichtleere bestehende Belege werden niemals ersetzt. Fehlende, leere, verkürzte,
veränderte oder falsch zugeordnete Medien/Journale bleiben erhalten und unbestätigt.
Bestände ohne Journal erhalten keine aus Dateinamen erratenen Segmentdaten.
Ein repariertes Segment macht einen unterbrochenen Take nicht vollständig.

Beim Bibliotheksvergleich berücksichtigt LocalStore.list jetzt die gespeicherte
Take-Dauer und die anderen vorhandenen Quellen vor dem Inventarfingerprint.
So behält ein bytegleicher Teilbestand seinen bereits verifizierten Archivbezug
nach Wiederöffnung. IDs, Medien, Größen/Hashes und Hinweise bleiben Bestandteil
des Vergleichs; echte Quelländerungen verwerfen den alten Bezug weiterhin.

### Web: unterbrochener Reparatur-Belegschluss (08.11.2026)

Auch beim Reparieren gilt erst ein frisch nachgeprüfter normaler Segmentbeleg.
Ein Abbruch vor dessen tatsächlichem close kann eine leere Platzhalterdatei
zurücklassen; das unveränderte Journal und die Medien erlauben den nächsten
Versuch. Ist close bereits erfolgreich, darf die nächste Prüfung den gültigen
Beleg lesen, ohne ihn neu zu schreiben. Berechtigungs-/Quotenfehler bestätigen
keine Medien und überschreiben weder Journal noch Medien. Ein UI-Abbruch kann
einen nativen Schreibaufruf nicht rückgängig machen: Die Speicheraktivität und
Sperren bleiben bis zu dessen tatsächlicher Beendigung belegt; weitere Arbeit
auf derselben Ablage wird vorher abgewiesen. Ein solcher verspätet geschlossener
Beleg wird beim nächsten Scan vollständig neu geprüft. Das ist kein Take-Abschluss.

Native Abgrenzung aus Quellenprüfung: Der normale Rust-Scan prüft kanonische
.segment.json und ignoriert zusätzliche Webjournale. 100.000 Segmenttripel
(Medium, Segmentbeleg, Webjournal) liegen rechnerisch innerhalb seiner
300.512-Einträge-Grenze pro Epoche; kein Lasttest dieser Obergrenze. Native
Reparatur erwartet vorher eine eigene segment-writer.lock und danach ihr
anderes .uncommitted-*.wav/mp4.pending.json-Schema. Sie zählt alle Dateien mit
.pending.json bereits vor dem Parsen gegen 128 Kandidaten. Ein hypothetischer
gemischter Epochenbestand könnte diese Grenze daher mit Webjournalen ausfüllen.
Native Reparatur unbelegter Webmedien oder eine Migration ist nicht implementiert
und wird nicht behauptet. Keine Löschung alter Journale als Umgehung.

### Web: konkurrierender Scan während einer Reparatur (08.11.2026)

Die Reparatur hält Segment- und Dateisperre bis zur Rückmeldung des Schreibaufrufs.
Ein anderer Tab prüft dieselbe persistierte Ablage mit frisch geöffneten Handles.
Ist der kanonische Beleg noch leer, überspringt der konkurrierende Scan die belegte
Reparatur und bestätigt den Kandidaten nicht. Ist der Beleg bereits dauerhaft
geschlossen, kann der Scan ihn regulär nach Größen-/Hashprüfung lesen, während die
Rückmeldung im ersten Tab noch aussteht; er schreibt dabei keinen zweiten Beleg.
Nach tatsächlichem Dateischluss und Freigabe der Sperren bleibt derselbe Beleg gültig.
Der Take bleibt partial. Der normale Raumzugang unter derselben gespeicherten
Teilnehmeridentität wird im zweiten Tab weiterhin abgewiesen; die Ablage bleibt lesbar.

Chromium kann während des offenen Schreibens genau <Belegname>.crswap in der
untersuchten Epoche sichtbar machen. Beim normalen close veröffentlicht der Browser
diese Bytes als kanonischen Beleg; das ist keine Anwendungsbereinigung. Der Test
bewahrt die Zwischenkopie, validiert sie gegen den vollständigen Kandidaten und
vergleicht die veröffentlichten Belegbytes exakt. Nur dieser verifizierte temporäre
Belegübergang wird gesondert behandelt; andere nichtleere Dateien bleiben vollständig
im Vergleich. Vor dem Close bleiben alle gelesenen Bytes/Änderungszeiten stabil,
danach bleiben Originale und wiederholte Prüfungen stabil. Keine Wiederherstellung
aus einer beliebigen .crswap-Datei wird implementiert oder behauptet.

### Web: Reparatur nach Schließen nur des Besitzer-Tabs (08.11.2026)

Ein zweiter Tab unter derselben gespeicherten Identität bleibt zunächst vom
Raumzugang ausgeschlossen und schreibt keinen konkurrierenden Segmentbeleg.
Beim Schließen des reparierenden Tabs werden dessen tatsächliche Web-Locks
für Raum, Segment und Belegdatei freigegeben. Der Browser und der zweite Tab
bleiben am Leben. Über den normalen Beitritt kann der verbleibende Tab dieselbe
persistierte Raum-/Teilnehmeridentität verwenden und den Bestand neu prüfen.
War der Beleg noch nicht geschlossen, wird er aus passendem Journal und erneut
geprüften Medien genau einmal hergestellt. War der Beleg schon dauerhaft
geschlossen, wird er nur gelesen; kein zweiter Schreibstream. Kein neuer Recorder.

Die gehaltene Chromium-Belegdatei .crswap wird vor Schließen des Tabs kopiert
und gegen den Kandidaten geprüft. Ihre Beendigung oder ihr Verbleib beim
browserseitigen Abbruch ist allein kein Medienbeleg. Der neue kanonische Beleg
muss die erwarteten Bytes/IDs/Hashdaten enthalten. Alle anderen nichtleeren
Originaldateien behalten Bytes und Änderungszeiten; wiederholte Scans ändern
danach auch den gesamten verbleibenden Rawbestand nicht. Keine manuelle
Swap-Bereinigung und keine allgemeine Wiederherstellung beliebiger Swapdateien.

### Gebundene periodische Clock-Beobachtungen (16.11.2026)

Neue Schreiber können zusätzliche gemessene Abbildungen unveränderlich unter
clocks/<mappingId>.json speichern. Erst ein eigenes events/<UUID>.json mit
type="clock-observation", formatVersion=1, localMs, recordingId, participantId,
trackId, epochId, anchorClockId und mappingId ordnet diese Abbildung ausdrücklich
dem lokalen Zeitursprung der bestehenden Spurepoche zu. anchorClockId ist
weiterhin die kanonische track.clock.id; Segmentbelege und ihre clockMappingId
bleiben unverändert. localMs belegt den lokalen Zeitpunkt der Beobachtung, nicht
den Mittelpunkt der zugrunde liegenden Messungen. Die Abbildung selbst behält
die tatsächliche ausgewählte Messreferenz. Gleicher Teilnehmer, gleiche
Koordinator-Epoche oder numerisch nahe Zeiten allein beweisen keinen gemeinsamen
lokalen Ursprung nach einem Prozessneustart. Ungebundene Altdateien werden nicht
nachträglich zu solchen Beobachtungen erklärt.

Der Webschreiber verwendet ausschließlich die noch aktiven Spuren derselben
RecordingSession und deren SessionClock. Er prüft die persistierte epoch.json
erneut einschließlich der vollständigen kanonischen Clock, lässt den vom Worker
gesetzten localStartMs erhalten und schreibt zuerst die Clock, dann das Ereignis.
Die bisherige 10s-Statusperiode stößt höchstens einen solchen Auftrag gleichzeitig
an; Finalisierung wartet dessen Metadatenaufträge ab. Die native PreparedTake-API
prüft zusätzlich die tatsächliche in-process Instant-Ursprungsidentität und die
kanonische Anfangsmessung. Archive.observe_clock prüft die gespeicherten Recording-,
Spurepochen- und Clockbelege unter der Aufnahmesperre vor unveränderlicher Ablage.
Diese native API ist komponentengeprüft; ihre periodische Anbindung an die
Plattformrecorder ist noch ausstehend. Ein verwaistes Clock-JSON ohne passendes
Ereignis erlaubt keine ergänzende Zuordnung.

Der native Sitzungsexport versucht eine ergänzende Abbildung nur, wenn die
kanonische vollständige Clock gültig ist und ausschließlich die bisherige
15.000ms-Projektionsgrenze überschreitet. Fehlende oder widersprüchliche
Anfangsbelege, unbekannte Epochen und unzureichende Messqualität bleiben Fehler.
Beobachtung und Clock müssen genau zu Aufnahme, Teilnehmer, Spur, Spurepoche und
Anfangsabbildung passen. Weiterhin mindestens drei Samples, höchstens 50ms
Unsicherheit, Drift zwischen 0,999 und 1,001, dieselbe nicht-offline
Koordinator-Epoche sowie Beobachtungsalter zwischen 0 und 15.000ms. Die
ausgewählte Messreferenz liegt nicht vor der kanonischen Anfangsmessung. Beide
Segmentgrenzen müssen innerhalb des unveränderten 15.000ms-Radius liegen.

Nur tatsächlich mit einer ergänzenden Abbildung abgeleitete Zeilen erhalten
observation={clockMappingId,metadataPath}; dieser separate Verweis nennt die
verwendete zusätzliche Clock und den exakten Ereignispfad im Teilnehmerpaket.
Die äußere clockMappingId der Zeile bleibt die ursprüngliche Segmentreferenz.
Die eingebettete SessionClockEvidence verwendet dann formatVersion=2; ohne
solche Auswahl bleibt sie bei 1. Dies ändert nicht die bisherige äußere
SessionExportManifest-Version. Die Auswahl ist deterministisch, nach
Spur/Epoche indiziert und budget-/abbruchbegrenzt; keine Multiplikation aller
Segmente mit allen Ereignissen. Rohmetadaten und Medien werden weiterhin mit
Hashbelegen kopiert. Weder Messfrische der Altdateien noch Eingangslatenz,
Driftkorrektur, timelineAligned oder retirementAllowed werden dadurch bestätigt.

### Native periodische Recorder-Anbindung (16.11.2026, TASK-0155 /477)

Die vorher offene native Anbindung ist jetzt im gemeinsamen Recorderpfad aktiv.
PreparedTake.measured_clock erzeugt einen nicht deserialisierbaren Snapshot mit
privaten Feldern, gebunden an Vorbereitungstoken, tatsächlichen Instant-Ursprung,
Aufnahme, Teilnehmer und vollständige kanonische Anfangs-Clock. Erst der eigene
Dateieigentümer bindet ihn an seine unveränderlichen Spuren und Spurepochen.
Bestehende Qualitäts-/Epoch-/15s-Prüfungen und die Originalformate bleiben erhalten.

Der vorhandene Session-Flush bietet höchstens alle10s eine aktuelle Messung an,
erst nach tatsächlichem lokalem Start und passendem Recording-Status. Gestoppte,
veraltete, fremde oder nicht bestätigte Takes erhalten keine Beobachtung. Ein
optionaler Clock-Auftrag wird nur in eine leere begrenzte Steuerqueue gestellt;
die übrigen drei Plätze bleiben frei. Auslassen bei Druck beendet keine Aufnahme.
Keine neue Timer-/Netzwerkschleife und keine Datei-IO im Signalisierungsloop.

Der vorhandene localtake-take-owner-Dateithread speichert die Beobachtungen pro
Spur über Archive.observe_clock. Ein einzelner ausstehender Snapshot wird durch
den neuesten ersetzt; der Mutex bleibt während IO frei. Abschluss sperrt neue
Aufträge, wartet die tatsächlichen Quell-/Writer-Joins und den letzten angenommenen
Snapshot ab und veröffentlicht erst danach Completion. Die Capture-Lease bleibt
bis dahin gehalten. Ablagefehler bewahren Originale und erzeugen höchstens einen
begrenzten Abschlussfehler. Der private, zurückgestellte iOS-Screen-Draft ignoriert
die optionale Clock-Nachricht; dies qualifiziert seinen Ursprung oder SDK-Pfad nicht.

Der21s-Integrationstest mit echtem Koordinator, SessionClock, normaler Factory,
Recorder und Datei-IO schreibt drei Beobachtungen: alle elf Segmente zugeordnet,
fünf über ergänzende gebundene Messungen, keines unmapped. OS-Auswahl/Pixels und
Codec sind synthetisch. Originalbytes/Änderungszeiten vor und nach Export exakt;
kanonische Segmentreferenzen und15.000ms-Radius unverändert. Keine Kalibrierung,
timelineAligned- oder retirementAllowed-Aufwertung und kein echter Mac-Sensorbeleg.
