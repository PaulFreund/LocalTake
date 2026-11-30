# Web-Wiederaufnahme: Vertrag und Nachweise

Ergänzung 12.11.2026, TASK-0155 / 333: Ein erst während der gemeinsamen
Aufnahme auftretender Gast-Video-Schreibstau ist im unveränderten Produktionsclient
zusätzlich geprüft. Beide normalen Gerätechecks bestehen zunächst; beide
Teilnehmer starten denselben Take und bestätigen je vier Anfangssegmente.
Erst danach werden Medien-Dateiabschlüsse genau des Gast-Videoworkers um drei
Sekunden verzögert. Die tatsächliche Dateiepochen-ID muss mit seiner
`init.track.epochId` übereinstimmen; andere Worker und die vorherigen Checks
bleiben unverzögert. Keine Änderung an Produktcode, Qualität oder Schutzgrenzen.

Der Rückstandsfehler erscheint nach 13,469 s ab Aktivierung der Verzögerung.
Zu diesem Zeitpunkt sind 18,16 s Video erfasst und 10,1448 s bestätigt:
8,0152 s Medienrückstand. Das ist keine Acht-Sekunden-Wanduhrfrist für einen
Dateiabschluss. Der Fehler ist beim Gast mit Hinweis auf weiterlaufende Spuren
sichtbar; der Host erhält den Spurfehler während der Take noch läuft. Der rohe
erste Workerfehler hat Zustand `failed`; nach vollständigem Nachsichern endet
diese Quelle als `partial`. Sämtliche 18,16 s bereits erfassten Videodaten sind
gespeichert. Gast-Audio und beide Hostquellen laufen weiter; Gast-Audio erreicht
27,605 s. Die später nicht mehr erfasste Videozeit bleibt ausdrücklich fehlend.
Sie wird durch vollständiges Drain oder quittierten Byte-Transfer nicht geheilt.

Nach normalem Hoststopp, direktem Originaltransfer und Archivierung bleibt die
Sitzung „Unvollständig“ und die Gastkarte „Teilbestand“. Der Hostbestand ist
verifiziert; der Gastbestand bleibt `complete=false`, auch nach einer weiteren
normalen automatischen Geräteprüfung. Alle 51 ursprünglichen Mediensegmente
stimmen beim Host mit Länge und SHA-256 ihrer Belege überein. Die acht vor der
Verzögerung geprüften Mediensegmente samt Belegen bleiben byte- und identitätsgleich.
Vier fertige MP4-/WAV-Dateien und 103 archivierte Metadatendateien stimmen zusätzlich
mit ihren Katalogprüfsummen überein. Die unvollständigen Gast-Rohdaten bleiben
tatsächlich sowohl beim Gast als auch beim Host erhalten. Nur der vollständige
Host-Rohbestand wird nach bestätigtem Archiv durch die normale Anwendung bereinigt.

Alle zehn Recorderworker und zehn Audio-Worklets einschließlich Vorbereitungen
sind beendet bzw. getrennt/verworfen, Ports geschlossen. Die drei eigenen
Prüfverzeichnisse sind entfernt. Keine Recorder-/Originalsperren oder ausstehenden
Sperranfragen bleiben. Raum-Identitätssperren sind während geöffneter Teilnahme
bestimmungsgemäß noch gehalten. Die zugrunde liegenden Testeingangsspuren bleiben
bis zum Browserende live. Beide eigenen Browser und der Koordinator sind tatsächlich
beendet; eigene Profile ohne Restprozesse. Keine beobachteten Runtime-/CSP-Ausnahmen
oder Abstürze.

Ein erfolgreicher finaler Fall in `work/task155-turn333-midtake-ui-a2-result.json`,
unabhängig nachgeprüft in `work/task155-turn333-postverify-result.json`. Der erste
Anlauf scheiterte vor Aktivierung des Staus an kollidierenden Belegdateinamen;
der exklusive Schreibschutz verhinderte eine Überschreibung. Originale und
Korrektur stehen in `work/task155-turn333-fixture-note.json`; kein zusätzlicher
bestandener Fall. Nur diese Nachweisergänzung verändert die Dokumentation,
alle 991 übrigen ausgewählten Eingaben und beide bestehenden Builds bleiben exakt.
Keine erneute Typ-/Unit-Prüfung oder neue Builds ohne Produktänderung.

Zwei frische Headless-Edge 157-Profile, ausschließlich Browser-Testgeräte,
tatsächlich 1280×720 bei 20 fps, gewählte 720p-Qualität mit 8 Mbit/s Zielrate,
Stereo-Eingang 44,1 kHz und Recorder mit 48 kHz Stereo. Isolierte OPFS-Handles ersetzen
das Ergebnis der Ordnerwahl; der normale Geräte-/Raum-/Aufnahme-/Transfer-/Exportcode
läuft. Sieben verzögerte Videoabschlüsse werden später tatsächlich beendet.
Ein Beobachter liest Hash-/Metadaten vor normaler bestätigter Rohdatenbereinigung
und lässt deren Originalaufruf durchlaufen. Das ist kein physischer Sensor-,
Ordnerdialog-, Datenträger-, Handy-/Wärme-, frischer Wiederaufnahme- oder
Langzeitlastnachweis und kein Nachweis der historischen Stami-Ursache.

Ergänzung 12.11.2026, TASK-0155 / 332: Auch der normale koordinierte
Host-/Gast-Ablauf besteht jetzt einen zusätzlichen Produktions-Integrationstest.
Der wiederholt um drei Sekunden verzögerte Video-Dateiabschluss im Gastcheck
führt zur Ablehnung. Der Host erhält diese Bereitschaftsmeldung samt Grund;
sein Aufnahmeknopf ist gesperrt. Ein Klick auf den gesperrten Knopf sendet
keinen Aufnahmeauftrag und legt keinen Take an. Während des ausdrücklichen
Gast-Retry bleibt der gemeinsame Start gesperrt. Erst nach erfolgreicher
Prüfung melden beide Teilnehmer Bereitschaft und der normale Hostknopf wird
freigegeben. Anschließend zeichnen beide unter derselben Take-ID auf; Raum-,
Teilnehmer-, Track-, Epochen- und Segmentidentitäten bleiben erhalten.

Gemeinsamer Stopp, direkte Originalübertragung und normale Archivierung
bestehen. Alle 14 ursprünglichen Mediensegmente sind beim Host mit ihren
korrekten Längen und SHA-256 bestätigt; die acht schon während der Aufnahme
geprüften Segmente samt Belegen bleiben bytegleich. Die Rohdaten wurden direkt
vor der normalen, bestätigten Bereinigung beobachtet; die Anwendung durfte
ihre tatsächliche Bereinigung danach ausführen. Zwei vollständige und zeitlich
verifizierte Teilnehmerbestände erscheinen beim Host, ebenso die abgeschlossene
Übertragung beim Gast. Die vier fertigen MP4-/WAV-Dateien und alle 41 archivierten
Metadatendateien stimmen zusätzlich mit ihren Katalogprüfsummen überein. Das
behauptet keine dauerhafte Aufbewahrung bereits bestätigt archivierter Rohdateien.

Alle zehn Recorderworker und zehn Audio-Worklets einschließlich Vorbereitungen
sind beendet bzw. getrennt/verworfen, Ports geschlossen. Alle drei eigenen
Prüfverzeichnisse sind entfernt. Keine Recorder-/Originalsperren oder ausstehenden
Sperranfragen bleiben; die Raum-Identitätssperren sind während der geöffneten
Teilnahme bestimmungsgemäß noch gehalten. Beide eigenen Browser und der lokale
Koordinator sind danach tatsächlich beendet, eigene Profile ohne Restprozesse.
Keine beobachteten Runtime-/CSP-Ausnahmen oder Browserabstürze.

Produktionsclient und gewählte 720p-/8Mbit/s-Qualität blieben unverändert. Der
Koordinator wurde mit der vorhandenen Rust1.99.1-MSVC-Toolchain aus demselben
gesicherten Stand offline und mit unveränderter Cargo.lock gebaut. Eine bestehende
`fetch_update`-Deprecationwarnung ist im Originalstderr erhalten; kein Buildfehler.
Der erste Cargo-Start fand das Werkzeug nicht im Suchpfad; erst der korrigierte
Aufruf mit dem vorhandenen exakten Toolchainpfad ist ein tatsächlicher Build.
Der erste Browserversuch traf beim zu frühen Raumstart die vorhandene Schutzprüfung
für noch laufende Dateiablage; der finale Ablauf wartet die abgeschlossene erste
Geräteprüfung ab. Diese Anläufe zählen nicht als zusätzliche bestandene Fälle.

Maßgeblich: ein erfolgreicher koordinierter Fall in
`work/task155-turn332-coordinated-ui-a2-result.json`, zusätzlich
`work/task155-turn332-postverify-result.json`. Testaufbau, Anlaufkorrekturen und
eine abweichende reine Konsolenreferenz sind in den lokalen Fixture-/Pfadnotizen
ausgewiesen; der gespeicherte finale A2-Befund ist unabhängig geprüft. Keine
Produktänderung, Qualitätsabsenkung oder gelockerte Schutzfrist. Keine erneute
Client-Typprüfung oder neuer Clientbuild für diese reine Nachweisergänzung.

Zwei frische Headless-Edge157-Profile verwenden normale getUserMedia-Auswahl
mit ausschließlich browsererzeugten Testgeräten und isolierte OPFS-Handles als
Ergebnis der simulierten Ordnerwahl. Tatsächliche Kamera1280×720 bei20fps;
künstlicher Stereo-Eingang44,1kHz und Recorder48kHz-Stereo. Ein Beobachter liest
Hash-/Metadaten unmittelbar vor bestätigter Rohdatenbereinigung und lässt den
Originalaufruf anschließend unverändert durchlaufen. Kein physischer Sensor-,
Ordnerdialog-, Datenträger-, Handy-/Wärme-, frischer Wiederaufnahme- oder
Langzeitlastnachweis. Ein erst während längerer Aufnahme auftretender Gaststau
und dessen sichtbarer Teilstatus sind separat zu prüfen. Die historische
Stami-Ursache bleibt offen.

Ergänzung 12.11.2026, TASK-0155 / 331: Der normale Ablauf der unveränderten
Produktionsoberfläche aus330 besteht jetzt zusätzlich den Integrationstest:
automatischer Gerätecheck mit wiederholten dreisekündigen Video-Dateiabschlüssen
→ sichtbare Fehlermeldung und gesperrter Aufnahmestart → ausdrücklicher Klick auf
„Erneut prüfen“ nach Wiederherstellung des Schreibverhaltens → gesperrter Start
während der Prüfung → „Aufnahmebereit“ und freigegebener Start → tatsächliche
lokale Aufnahme → normaler Stopp → „Vollständig / Verifiziert“ unter „Aufnahmen“.
Die sechssekündige Prüfung, ihr automatischer Timer und die normalen
Produktions-Komponenten blieben aktiv; keine nachgebildete StudioRuntime.

Beide Prüfungen und die Aufnahme behalten dieselbe Teilnehmeridentität und
die gewählte 720p-Qualität. Alle sechs abschließenden Mediensegmente stimmen
mit Länge und SHA-256 ihrer Belege überein; die vier bereits während der Aufnahme
geprüften Mediensegmente samt Belegen bleiben bytegleich und behalten ihre
Track-/Epoch-/Sequenzidentität. Beide Quellen enden als gespeichert. Beide
eigenen temporären Prüfverzeichnisse sind tatsächlich entfernt. Alle sechs
Recorderworker enden; alle sechs Audio-Worklets einschließlich Vorbereitungen
sind getrennt, verworfen und ihre Ports geschlossen. Recorder- und
Originalsperren sind während der Aufnahme vorhanden und danach vollständig
freigegeben; keine ausstehenden Sperranfragen. Keine beobachtete Runtime- oder
CSP-Ausnahme, kein Browserabsturz. Eigener Browser und lokaler Server beendet.

Der Test verwendet ein frisches Headless-Edge157-Profil, die normale
getUserMedia-Geräteauswahl mit ausschließlich vom Browser erzeugter Kamera und
Mikrofon sowie einen isolierten OPFS-Ordner als simuliertes Ergebnis der
Ordnerauswahl. Der Produktionscode selbst ist unverändert. Die Testkamera
liefert tatsächlich1280×720 bei20fps; Profil720p und8Mbit/s-Zielrate bleiben
erhalten. Das künstliche Stereo-Eingabegerät meldet44,1kHz, der Recorder
speichert48kHz-Stereo. Das beweist weder physische Sensoren oder Ordnerdialoge
noch reale Datenträger-, Handy-/Wärme-, Raum-/Mehrteilnehmer-, Wiederaufnahme-
oder Langzeitlast-Eignung. Die historische Stami-Ursache bleibt offen.

Maßgeblich ist ein erfolgreicher Integrationsfall unter
`work/task155-turn331-production-ui-a2-result.json`; Controller, sichtbare
DOM-Zustände, Originalbestände und Prüfsummen liegen daneben. Der erste Lauf
scheiterte nach erfolgreichem Stopp an einer falschen Metadatenadresse im
Testskript (`track.json` statt `epoch.json`); sein unveränderter Fehlerbeleg und
die Korrektur stehen in `work/task155-turn331-fixture-note.json`. Er zählt nicht
als zusätzlicher bestandener Fall. Keine Assertions, Qualitätsvorgaben oder
Schutzfristen wurden gelockert. Keine erneute Typprüfung oder neuer Build für
diese reine Nachweisergänzung; der getestete Produktionsbuild und alle991
übrigen ausgewählten Eingaben bleiben exakt auf330.

Ergänzung 12.11.2026, TASK-0155 / 328–330: Die Geräteprüfung darf eine
zu langsame Konfiguration nicht allein deshalb freigeben, weil ihre Daten
nach dem Stopp noch vollständig gesichert werden. Der bisherige tatsächliche
Sechs-Sekunden-Check gab wiederholte dreisekündige Video-Dateiabschlüsse frei:
Vor dem Stopp war erst ein Videosegment bestätigt, nach dem Nachsichern war
der Prüfbestand vollständig. Eine längere Aufnahme unter derselben künstlichen
Verzögerung traf anschließend die bestehende Acht-Sekunden-Rückstandsgrenze.
Video blieb Teilbestand, Audio lief weiter; alle 19 abschließenden Segmenthashes
und frühere Belege waren korrekt. Das reproduziert eine Falschfreigabe,
nicht die historische Ursache des Stami-Ausfalls.

Der Gerätecheck verlangt jetzt mindestens zwei bestätigte Segmente jeder Quelle
noch während seiner laufenden sechssekündigen Aufnahme. Diesen Stand friert er
vor dem Stopp ein. Der normale Abschluss und das vollständige Rücklesen mit
Prüfsummen bleiben zusätzlich erforderlich. Erst danach wird die Konfiguration
freigegeben. Nachsichern allein reicht nicht mehr. Bei fehlender laufender
Bestätigung bleiben Aufnahmebereitschaft und Freigabe ausgeschaltet; die Meldung
verlangt, Aufnahmeordner und gewählte Qualität zu prüfen und den Gerätecheck
erneut zu starten. Aufnahmequalität, Acht-Sekunden-Medienzeitgrenze, Bytebudgets,
30 Sekunden Abschlussstillstand und zwei Minuten Gesamtabschluss bleiben
unverändert. Die App senkt die Qualität nicht selbstständig.

Die finale Typprüfung, Codeformatierung und alle 14 vorhandenen gezielten
Readiness-Regressionen bestehen. Fünf tatsächliche Browserfälle bestehen
auf dem unveränderten Guard-Entwurf aus Turn329. Verwendet wurden die echte
StudioRuntime.probe-Methode in einer begrenzten Laufzeitfixture, echte
RecordingSession-/Recorderworker-/WebCodecs-/OPFS-Pfade, erzeugtes
1280×720/30fps-Canvasvideo mit einer Zielrate von 8Mbit/s und 48000Hz-Stereo-Audioton.
Headless Desktop Edge 157.0.4341.46 und Softwareencoding ersetzen keine
physische Ordner-/Geräte- oder Handyprüfung und keinen normalen Studioablauf.

| Verzögerung der ausgewählten Quelle     | Aufnahmefreigabe | Bestätigte Segmente dieser Quelle vor Stopp |
| --------------------------------------- | ---------------- | ------------------------------------------- |
| Keine, Video als Vergleich              | Ja               | 2                                           |
| Ein Videoabschluss um 2,5 Sekunden      | Ja               | 2                                           |
| Ein erster Videoabschluss um 5 Sekunden | Nein             | 0                                           |
| Jeder Videoabschluss um 3 Sekunden      | Nein             | 1                                           |
| Jeder Audioabschluss um 3 Sekunden      | Nein             | 1                                           |

Auch die abgelehnten Prüfaufnahmen wurden vollständig verifiziert und nur ihre
eigenen temporären Prüfverzeichnisse anschließend tatsächlich entfernt.
Alle Recorderworker waren danach beendet; gemeinsam verwendete synthetische
Tracks blieben bis zur ausdrücklichen Fixturebereinigung live. Eigener Browser,
Vite-Prozess und ursprünglicher Prüfaufruf sind vollständig beendet. Ein neuer
Produktionsbuild mit Offline-Cache besteht lokal; keine Veröffentlichung.

Die Ablehnung des einmaligen fünfsekündigen Anfangsstaus ist bewusst vorsichtig,
auch wenn nach dem Stopp alles gesichert werden kann. Ein erneuter Gerätecheck
ist erforderlich. Zwei rechtzeitig bestätigte Segmente sind eine begrenzte
Startvoraussetzung und keine Zusage für spätere Dauerlast. Die in Turn328 geprüften
einzelnen Close-Verzögerungen bleiben getrennte Evidenz. Ihre Fehlermeldungen
benennen jetzt den Rückstand der Aufnahmezeit: Die Acht-Sekunden-Grenze misst
nicht die Wartezeit eines einzelnen nativen close-Aufrufs.

Der erste neue Testaufbau aus Turn329 blieb durch angehaltenen Debuggerstart vor
Recorderstart hängen. Originalskript und Fehlerbericht sind erhalten; daraus
wird keine Produktdiagnose abgeleitet. Der korrigierte Testaufbau startet Ziele
normal und kontrolliert die Injektion ab dem ersten Mediensegment. Frühere
Varianten werden nicht zur finalen Testzahl addiert.

Maßgeblich: work/task155-turn329-reproduction.json für den ursprünglichen
Fehler; work/task155-turn330-checks-result.json,
work/task155-turn330-positive-a2-browser-result.json und
work/task155-turn330-build-result.json für die finale Prüfung. Die genaue
Stami-Ursache, der normale Studio-/Retryablauf, physische Datenträger-/Geräte-
und Handy-/Wärmeabnahme bleiben offen. Kein Produktivrollout aus diesem Task.

Ergänzung 12.11.2026, TASK-0155 / 327: Eine verstummte Quelle ohne Geräteende
konnte weiter als laufende Aufnahme erscheinen. Die Acht-Sekunden-Prüfung im
Recorderworker benötigt ein neues Medienpaket und erreicht diesen Fall nicht.
Die neue Sitzungsprüfung läuft nur nach ausdrücklichem Aufnahmestart. Nach acht
Sekunden ohne beobachteten Medienfortschritt fordert sie einen aktuellen
Workerstatus an, mit zwei Sekunden Antwortfrist. Neue erfasste Medien oder
bestätigte Segmente erneuern die Frist. Metadatenbewegung, unveränderte
Statusmeldungen, wiederholte Startmeldungen und alte Antworten tun das nicht.
Zeigt die frische Antwort zusätzlichen Fortschritt, folgt eine neue Frist;
acht Sekunden sind deshalb keine garantierte gesamte Erkennungsdauer.

Bleibt die Quelle ohne Fortschritt oder Antwort, wird ihr Fehler sofort mit den
bisher bestätigten Zählern angezeigt. Nur ihr Recorder erhält Stop; die übrigen
Quellen und gemeinsam verwendeten Tracks laufen weiter. Die bisherigen
Abschlussgrenzen von 30 Sekunden ohne Schreibfortschritt und zwei Minuten
insgesamt bleiben erhalten. Alte Erfolgsantworten bestätigen keinen Abschluss;
die ursprüngliche Fehlerursache bleibt auch bei überschrittenem Abschluss erhalten.
Vorbereitung ohne Start aktiviert diese Prüfung nicht. Gesicherte Originale,
Zeitstempel-, Bytebudget-, Journal- und Hashregeln bleiben unverändert.

48 gezielte Vitestfälle auf dem finalen Stand bestanden, darunter fünf neue
Fälle für fehlende Eingaben, Antwort-/Abschlussfristen, echte Fortschritte,
verspätete Antworten und den tatsächlichen Audio-Worker mit WAV-/Exportbytes.
Zwei ursprüngliche Fälle reproduzierten die fehlende Überwachung vor dem Fix.
Typprüfung, Codeformatprüfung und Produktionsbuild mit Offline-Cache bestanden.
Negative Befunde und neue Testfixturekorrekturen sind im Ergebnis separat erhalten;
frühere Varianten werden nicht zur finalen Testzahl addiert.

Ein frischer isolierter Desktop-Edge-Lauf 157.0.4341.46 prüft tatsächliche
RecordingSession-/Worker-/WebCodecs-/OPFS-Pfade mit erzeugtem Canvasbild und
Audioton. Nach vier bestätigten Segmenten wurde ausschließlich die weitere
Canvaslieferung angehalten; beide synthetischen Tracks blieben live. Zwei echte
Statusabfragen belegten erst zusätzlichen, dann unveränderten Medienstand.
Nach rund 16 Sekunden ohne Canvaslieferung endete nur der Videorecorder mit
Teilstatus; Audio schrieb weiter. Nach dem gemeinsamen Stop waren beide Worker
beendet. Alle 14 abschließenden Segmenthashes sowie die vier alten Belege blieben
korrekt; eine neue Seite öffnete denselben Teilbestand mit denselben Identitäten
und Segmenten. Eigener Browser endete mit Exit0, eigener Vite-Prozess per SIGTERM;
der ursprüngliche Prüfaufruf wurde vollständig abgewartet. Keine vom Prüftreiber
beobachtete Seitenausnahme oder CSP-Verletzung. Dies ist eine synthetische Desktop-/OPFS-Prüfung, kein
physischer Geräte-, nativer Ordner-, Transfer- oder Mischsitzungsnachweis.

Diese zusätzliche Lücke ist behoben. Die genaue Ursache des bei Stami gemessenen
Erfassungs-/Schreibstaus ist damit weiterhin nicht nachgewiesen. Neuer Code wurde
aus diesem Task nicht produktiv ausgerollt. Maßgebliche Belege:
work/task155-turn327-result.json, work/task155-turn327-positive-a3-result.json,
work/task155-turn327-browser-result.json und work/task155-turn327-build-result.json.

Native Android-Ergänzung 05.11.2026: Activity-Resume und gültiges Fenster sind
gemeinsam Voraussetzung für Raumbefehle. Pause/Stop/Fensterverlust melden eine
zusammengefasste Unterbrechung; Destroy bleibt endgültig. Der gemeinsame Actor
behält tatsächliche Besitzer bis zu deren Join und verlangt danach eine bewusste
Raumöffnung. Erste Aktivierung ist keine Aufnahmeunterbrechung. Windows-Tests
belegen Abbildung und Actorzulassung. Ein isolierter Android-16-Emulator mit
ARM64-Übersetzung belegt inzwischen echte Raumerstellung, Trennung beim
Homescreen-Wechsel und bewusste Wiederöffnung nach Rückkehr und Prozesskill
mit bytegleichen Zugangsdaten und derselben Teilnehmer-ID. Keine Medien erfasst;
persistierte Segmente, physischer Suspend/Kill und Dateifreigaben bleiben eigene
Nachweise. [Android-Vertrag und Grenzen](android-native.md).

Native Ergänzung 04.11.2026: Originalmasken sind flüchtige Audio-/Kamera-
Einstellungen; sie werden nach Anwendungsneustart nicht aus Dateien abgeleitet.
Vorhandene stille/schwarze Originalabschnitte werden bei Resume/Transfer/Export
unverändert geprüft und erhalten. Der geordnete Spurabschluss enthält eine
Zählwarnung maskierter zugelassener Eingaben; nach hartem Abbruch kann sie fehlen.
Keine Rekonstruktion verlorener Samples oder einzelner Maskenumschaltzeitpunkte.

Native Geräteersatzwahl ist ebenfalls flüchtig und wird nicht aus alten
Originaldateien übernommen. Ein vorbereiteter/laufender Take behält seinen
gebundenen Quellenplan; die neue Wahl gilt danach. Raumwiederöffnung innerhalb
derselben Anwendung verwendet die letzte Auswahl nach tatsächlichem Quellenabbau.
Nach Anwendungsneustart Geräte ausdrücklich erneut wählen; gesicherte Originale
und persistierte Raum-/Teilnehmeridentitäten bleiben unabhängig davon erhalten.
Expliziter Ersatz oder erneutes Bestätigen eines Geräts kann eine nach vorigem
Quellenfehler gesperrte Vorbereitung wieder freigeben, erst nach tatsächlichem
Quellenabbau. Alte Aufnahme-IDs, Fehler-/Teilstatus und Dateien werden dabei nicht
ersetzt. Neue Format-/Ablageprüfung erfolgt erst durch den nächsten Prepare.

Native Abschlussmeldung nach Programmneustart: Nach tatsächlichem geordnetem
Raum-/Recorderabbau wird der letzte finale Status je gespeicherter
Server-/Raum-/Teilnehmeridentität im Profil gesichert. Er wird nur dem passenden
aktuellen Koordinator-Take erneut gemeldet; kein Quellenstart, Prepare oder Take
folgt daraus. Fehlerhafte Historie sperrt diese Raumöffnung und bleibt erhalten.
Ein harter Abbruch vor der Speicherung ist damit nicht neu abgedeckt. Dies ist
keine Originalprüfung, Importbestätigung oder Löschfreigabe.

Am 05.11.2026 frisch auf Windows mit synthetischen Quellen geprüft: vier Fälle
(gemischt/reines Audio, jeweils Teilbestand/fertig), je drei neue Prozesse auf
demselben Profil. Historischer Status und Identität bleiben exakt, ein neuer
Take braucht einen ausdrücklichen Start und erhält eine neue ID; Öffnen/Schließen
ohne Take verändert die letzte Meldung nicht. Zusätzliche falsch gebundene Historie
sperrt die Öffnung vor Medienadaptern und bleibt bytegleich erhalten. Die acht
Teilnehmeraufnahmen sowie vier aus der Suspend-Regression wurden unabhängig
aus der Ablage gelesen; kein neuer Hartabbruch- oder physischer Gerätenachweis.

Zusätzlicher nativer Kern-/CLI-/Slint-Weg: vollständige Rohoriginale ausdrücklich in ein
zweites lokales Archiv übernehmen. Identitäten und bekannte Originalbytes bleiben
erhalten; Wiederholung prüft vorhandene Dateien erneut und ersetzt keine Konflikte.
Der eigene Importbeleg folgt erst auf den letzten Quell-/Zielabgleich. Der erste
Umfang weist Teilbestände vor Beginn der Übernahme ab und erhält sie in der Quelle;
er ersetzt weder deren bisherige Recovery noch einen Netzwerk-Transfer oder eine
Originalfreigabe. Slint verwendet die gewählte Quellablage, vollständige
Teilnehmerauswahl und einen ausdrücklich bestimmten zweiten Zielordner.
Ein gemeinsamer Dateibesitzer hält Profil/Quelle/Ziel bis zum tatsächlichen Ende,
auch bei Abbruch. Fehler und Quellwechsel entfernen alte Erfolgsanzeigen;
Wiederholung erhält Originalbytes und Änderungszeiten. Keine automatische
Raum-/Capturewiederaufnahme. Siehe [nativer Importvertrag](native-clients.md).

Der getrennte Kern-/CLI-Teilimport übernimmt nun bestätigte Segmente und gültige
bekannte Metadaten aus unvollständigen Beständen. Der Aufnahmeabschluss,
beschädigte/unbestätigte Medien und unbekannte Dateien bleiben in der Quelle.
Ein eigener Teilbeleg bindet die kopierte Dateimenge und getrennte beobachtete
Quell-/Zielhinweise. Quelle/Ziel bleiben ausdrücklich unvollständig; keine
Netzwerkbestätigung, Originalfreigabe oder automatische Wiederaufnahme. Wiederholung
erhält Bytes/Änderungszeiten. Der strenge Vollimport kann später denselben Zielbestand
mit dem authentischen passenden Abschluss vervollständigen und erhält den alten
Teilbeleg. Slint verwendet die getrennte Aktion „Bestätigten Teilbestand übernehmen“
mit ausdrücklich gewählten vollen IDs und zweitem Zielordner. Fortschritt/Abbruch
teilen denselben Dateiarbeiter; Quell-/Ziel-/Profilbesitzer bleiben bis zum echten
Ende gebunden. Ergebnis nennt getrennte Quell-/Zielhinweise und ausdrücklich keinen
übernommenen Abschluss. Fehler und Quellwechsel entfernen alte Erfolgsdetails.

Stand 02.11.2026, TASK-0155. Ausgangspunkt ist `origin/main` **8de47d6**;
die folgenden Änderungen liegen lokal zur Review. Physische Ordner-/Android-
Nachweise bleiben offen. Nach Schließen der bekannten frühen Kernfehler hat die
unabhängige Desktop-Leistungsmessung aus Phase 2 begonnen; native Clients folgen
danach. Siehe [Leistungsmessung](mobile-performance.md).

Eine Wiederaufnahme findet vorhandene Arbeit wieder. Sie verspricht keine
unterbrechungsfreie Erfassung über einen beendeten Prozess. Verlorene, noch nicht
geschlossene Segmente oder nie erfasste Samples können nicht rekonstruiert werden.

## Persistenz und Identität

| Zustand                                                          | Maßgebliche Ablage                                                                                            | Wiederherstellung                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Raum und Teilnehmer                                              | `localtake-rooms` im Browserprofil, einschließlich signiertem Zugang                                          | Passenden Raumlink öffnen; gespeicherte Identität verwenden. Eine fehlschlagende Speicherung darf keine neue Verbindung unter ungesicherter Identität starten.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Ordnerzugang                                                     | Handle in IndexedDB; Dateien im gewählten Ordner                                                              | Berechtigung erneut anfragen. Ohne Freigabe wird kein neuer Aufnahmebestand anstelle des alten angelegt.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Take, Spur, Epoche                                               | `recording.json`, `track.json`, `epoch.json`                                                                  | Unveränderliche IDs und Metadaten aus dem Ordner lesen; nicht anhand der aktuellen Geräteauswahl neu erfinden.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| Gesichertes Mediensegment                                        | Geschlossene MP4-/WAV-Datei und passender Segmentbeleg mit Größe/SHA-256                                      | Vollständig lesen und prüfen. Unbelegte Reste erhalten und melden; nicht als verifizierte Originale quittieren.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Unterbrochene Clock-/Ereignisdatei                               | Originaldatei einschließlich leerem Platzhalter                                                               | Inhalt und Clock-ID prüfen, Fehler mit Pfad melden. Bestätigte Medien bleiben übertragbar/exportierbar; beschädigte Zusatzdateien werden byte-/hashgetreu mitgenommen und der Take bleibt unvollständig.                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| Gemeinsame Teilnehmerliste                                       | Hostmanifest `session.json`, später `metadata/participants.json`                                              | Auch ausstehende oder offline befindliche Teilnehmer früherer Takes bleiben sichtbar. Kein Sieben-Tage-Ablauf mehr.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Teilübertragung                                                  | Bereits geschlossene Dateien am Empfänger                                                                     | Erneutes Inventarangebot, Abgleich von Größe/Hash; bestätigte Dateien überspringen, ungesichertes Teilsegment vollständig wiederholen.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Quittierte Übertragung                                           | Gastbeleg aus Zielidentität und Inventarfingerprint; Transferkatalog                                          | Wiederholtes Speichern desselben Belegs ist idempotent. Ungültigen Beleg erst nach frischer geprüfter Hostbestätigung erneuern und rücklesen. Originale erst nach dauerhaftem passenden Beleg und Katalog entfernen; Teilbestände behalten.                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| Archiv erneut öffnen/exportieren nach geänderter Sortierumgebung | Neue Archivkataloge mit explizitem json-canonical-ordinal-v1; alte Belege ohne Profilfeld bleiben Legacy      | UTF-16-Schlüsselordnung und ordinale UUID-/Sequenzschlüssel binden Werte unabhängig von Locale/Property-Reihenfolge. Wiederholung prüft Ausgaben/Timeline auch nach Rohsegmentfreigabe. Alte Profile werden erhalten; unbekannte/null-Profile abgewiesen. Transferquittungen behalten ihr bisheriges Verfahren.                                                                                                                                                                                                                                                                                                                                                                   |
| Export                                                           | Medien, Exportmarker, Originalmetadaten und Archivkatalog im Takeordner                                       | Dateien erneut prüfen; derselbe Take nutzt denselben Ordner. Ein Exportfehler lässt Originale bestehen.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| Native Web-Snapshotveröffentlichung                              | Native Originalquelle bleibt erhalten; geprüftes Zwischenpaket und danach Web-Dateien in separater Zielwurzel | Kern/CLI/Slint verwenden denselben gehaltenen Auftrag. UI wählt volle Quelle/Zielwurzel und zeigt den eigenen UTC-Pfad. Katalog wird zuletzt ohne Ersetzen geschrieben. Prozessabbruch vor ihm hinterlässt keine bestätigte Archivdeklaration, geprüfte Dateien sind wiederverwendbar. Derselbe Snapshot erhält Bytes/Dateizeiten; neue Inventare und veränderte Dateien ergeben Konflikt. Webleser kann aus Katalog/Timeline ohne Rohsegmente erneut exportieren. Kein nativer Import oder Retirement.                                                                                                                                                                           |
| Nativer Web-/Originalabgleich                                    | Vorhandener ausdrücklich gewählter lokaler Teilnehmerbestand und Web-Snapshot, auch in derselben Wurzel       | Kern/CLI/Slint verlangen volle IDs, gleiche native Inventarprojektion und vollständige neu aufgebaute bekannte Originaldeskriptoren. Slint verwendet den angezeigten nativen UTC-Pfad im gewählten Export-/Webordner; andere Webpfade bleiben Kern/CLI. Zweifache Rohhashprüfung, Web-Dateiprüfung vor/nach dem Abgleich, frischer Quellplan und bytegleicher letzter Katalog. Abbruch/Fehler erhalten Dateien; Profil, beide Archivbesitzer und exklusive Quellbindung bleiben im gemeinsamen Dateiauftrag bis zum echten Join erhalten. Beginn/Fehler/Abbruch, Aktualisierung und Archivwechsel entfernen alte Erfolgsdetails. Kein gespeicherter Lösch-/Import-/Transferbeleg. |
| Aktiver Recorder                                                 | Laufende Capture-/Workerinstanzen, zusätzlich Dateibelege                                                     | Reine Signalisierungswiederverbindung behält den Recorder. Ein neuer Tab meldet einen alten aktiven Status als `partial`; neue Aufnahme verwendet neue Take-ID.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Natives Live-Audio zwischen Takes                                | Flüchtiger, ausdrücklich freigegebener erster Mikrofoneingang; keine Take-/Originaldateien                    | Pause und Raumende stoppen Quelle/Encoder; Fortsetzen oder Aufnahmevorbereitung warten auf tatsächlichen Join vor einer neuen Öffnung. Alte Puffer bleiben an ihre Freigabegeneration gebunden. Aufnahmevorbereitung/Takeende unterbrechen die Liveausgabe. Quellenfehler bleiben sichtbar, ohne automatischen Öffnungsretry. Kein Hintergrundaufnahme-/Suspend- oder physischer Gerätebeleg.                                                                                                                                                                                                                                                                                     |
| Native Livekamera/Vorschau zwischen Takes | Flüchtiger, ausdrücklich freigegebener erster Kameraeingang mit direktem NV12 720p30; keine Originaldateien | Livepause beendet Quelle/Encoder und zugeordnete Vorschau; Aufnahmevorbereitung wartet auf tatsächliche Audio-/Videojoins. Alte Eingabebilder und laufende Vorschaukonvertierungen bleiben an die Freigaberevision gebunden. Nach Takeabschluss neuer Liveeingang bei weiter gültiger Freigabe. Während einer Originalaufnahme pausiert Live unabhängig von Original/Vorschau. Sichtbare Unterbrechung an Takegrenzen, kein automatischer Retry nach Fehler. Sensor-/Lifecyclebeleg und Vorschau ohne Livefreigabe vor Aufnahme offen. |
| Native lokale Vorschau ohne Live | Flüchtige eigene lokale Freigabe der ersten ausgewählten Kamera, anfangs aus; direkter NV12-720p30-Eingang, kein Originalwriter | Keine RTC-Sendefähigkeit oder Liveencoder ohne separate Livefreigabe. Quellen-/Freigabewechsel zwischen Takes wartet auf tatsächlichen Vorgängerjoin und unterbricht Ansicht; Vorschaupause schließt den reinen lokalen Eingang. Eigene Generation verhindert alte Bilder/Fehler nach schnellem Entzug/Fortsetzen. Während Take pausiert nur die Anzeige. Raum-/Archivbesitzer bleiben erforderlich; keine physische Geräte-/Suspendabnahme. |
| Koordinator                                                      | Raum-/Takezustand im RAM, dauerhaft konfigurierter Signaturschlüssel                                          | Zugang bleibt bei gleichem Schlüssel gültig. Verwaiste lokale Recorder schließen beim Wiederanmelden ab, Originale behalten die Take-ID. Geänderte/abgelaufene Zugangsdaten sind kein Verlust lokaler Dateien.                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |

Ausstehende und unvollständige Originale haben **kein automatisches Ablaufdatum**.
Vollständige Originale werden nur im quittierten Transfer-/geprüften Exportablauf
bereinigt. Diagnostische Prüfaufnahmen bleiben gesonderte, bekannte temporäre
Bestände. Native Browseraufrufe lassen sich durch einen JavaScript-Timeout nicht
zuverlässig abbrechen.

Hintergrund-Scans, Transfer-/Exportdateiarbeit und Dateischritte der Geräteprüfung
haben eine **30-Sekunden-Inaktivitätsfrist**. Fortschritt verlängert sie; große
gesunde Vorgänge haben kein solches Gesamtlimit. Nach Timeout endet das Warten
der Oberfläche, aber die tatsächlichen nativen Promises, Original-/Exportsperren
und die Sperre der ausgewählten Ablage bleiben bis zum Ende der Operation
erhalten. Weitere Versuche starten dort keine neue native Arbeit. Späte Antworten
dürfen weder ein ACK noch Katalogabschluss oder Originalbereinigung auslösen.
Ein frischer Versuch prüft den Bestand erneut. Das gilt auch nach einem kürzeren
inneren Schreibtest-Timeout. Optionales Löschen bekannter Prüfpfade bleibt ein
separater Warnungsfall; ein Löschhänger sperrt keinen erfolgreich geprüften Ordner.

## Unterbrechung × Arbeitsphase

**A** = automatisierter Test mit Speicher-/Geräte-/Transportmodell oder echter
lokaler Serverinstanz; **B** = tatsächlicher Desktop-Edge-Browser mit synthetischen
Medien und isolierter Diagnoseablage; **offen** = konkreter Nachweis fehlt.
Ein Modelltest ist keine physische Android-, Datenträger- oder Geräteabnahme.

| Unterbrechung                                 | Vorbereitung                                                                                                           | Aufnahme                                                                                                                                                                                                    | Stop/Finalisierung                                                                                                                                        | Teiltransfer / quittiert                                                                                                                                           | Export / erneuter Export                                                                                                                                |
| --------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Reload                                        | A: Link, Identität, Freigabe                                                                                           | A: alter Status wird `partial`; B: Tabende beider Rollen                                                                                                                                                    | A/B: Host und Gast bei offenem, künstlich angehaltenem `completion.json`-Close neu geladen; verifizierte Segmente übertragen, Teilbestand bleibt sichtbar | B: Gastreload während gedrosseltem Transfer, vollständiger Abschluss                                                                                               | A/B: Host bei offenem, künstlich angehaltenem Exportmedien-Close neu geladen; automatischer und wiederholter Export in denselben Takeordner             |
| Tab schließen und erneut öffnen               | A/B: gleiche Identität und Ablage                                                                                      | B: Gast und Host getrennt, gespeicherte Hashes/Spur-/Epochen-IDs erhalten                                                                                                                                   | A: unvollständige Originale bleiben sichtbar                                                                                                              | A/B: Host und Gast zeitversetzt wieder da; Sender wartet auf Ziel                                                                                                  | B: ursprüngliche Sessionordner und vier historische Takes mit Teilnehmerlisten wiedergefunden                                                           |
| Gesamten Browser neu starten / hart beenden   | B: beide vollständigen Browserprozesse regulär beendet und mit denselben separaten Festplattenprofilen wieder geöffnet | B: Browserprozesse beider Rollen mit `taskkill /T /F` beendet; getrennt davon beide Renderer per CDP abgestürzt; zuvor verifizierte Segment-Hashes und Identitäten erhalten, Bestände korrekt unvollständig | B: Wiederöffnung der unterbrochenen Takes; regulärer Stopp nach Wiederbeitritt, wenn Take noch aktiv                                                      | B: Browser nach quittiertem Teiltransfer erneut gestartet; keine neue Uploadwarteschlange                                                                          | B: Wiederöffnung und mehrmaliger Export aus den persistenten Profilen                                                                                   |
| Appwechsel, Sperren, OS-Suspend / Kill        | offen am Handy                                                                                                         | offen am Handy; Hintergrundaufnahme nicht garantiert                                                                                                                                                        | offen am Handy                                                                                                                                            | A/B: veralteter Socket; CDP friert Gast-Renderer bei ausstehendem Upload 25 Sekunden ein, danach Freigabe und Transfer mit gleichen Hashes. Kein OS-/Handynachweis | offen am Handy                                                                                                                                          |
| Offline/Online, Netzwechsel                   | A: ausstehende/überholte Anfragen                                                                                      | B: erzwungener Socketersatz behält denselben Recorder; echter Netzwechsel offen                                                                                                                             | A: Gast kann nach Hoststopp bei Wiederverbindung abschließen                                                                                              | A: Dateibelege und Wiederholung nach Fehler                                                                                                                        | A: lokale Arbeit unabhängig vom Koordinator                                                                                                             |
| WSS/WebRTC/DataChannel-Abbruch                | A: verspätete Antworten werden ignoriert                                                                               | A/B: Signalisierungswiederverbindung; neue Liveverbindung                                                                                                                                                   | A: Status-/Stopbehandlung                                                                                                                                 | A: alte Channel-Ereignisse greifen neue Transfers nicht an; wiederholte Hashquittierung                                                                            | A: verlorenes finales ACK wird aus geprüftem Archiv beantwortet                                                                                         |
| Host/Gast zeitversetzt zurück                 | A: Raumzuordnung                                                                                                       | B: jeweils ein geschlossener Aufnahmetab                                                                                                                                                                    | A/B: zurückgekehrter Host kann verbliebenen Gast stoppen                                                                                                  | A/B: automatische Sammlung bei beiderseitiger Verfügbarkeit                                                                                                        | B: je Take ein gemeinsamer Ausgabeordner                                                                                                                |
| Koordinatorneustart                           | A: signierter Zugang über echten Serverneustart                                                                        | A/B: tatsächlicher Abbruch/Neustart des isolierten Koordinators bei laufenden Recordern; beide schließen unter derselben Take-ID ab                                                                         | A/B: lokale Finalisierung nach neuem Welcome, Segment-Hashes erhalten                                                                                     | A/B: automatische Sammlung beider Originalbestände nach tatsächlichem Neustart                                                                                     | A/B: Kataloge und Hostmanifest unabhängig vom Server-RAM                                                                                                |
| Wiederholtes Resume / mehrere Tabs            | A: überholte Raumantwort, persistente Identität                                                                        | B: zweiter Tab derselben Identität wird abgewiesen; erster Recorder und Socket bleiben aktiv                                                                                                                | A: Recordersperre und wiederholter Stop                                                                                                                   | A: 105 serielle Transferwiederholungen ohne Medien-Neuversand; aktive Angebote bei Historienbereinigung erhalten; Belegretry nach Katalogfehler                    | A/B: wiederholter Export erzeugt keinen weiteren Takeordner                                                                                             |
| Ordner-/Geräterechte entziehen, neu freigeben | A: simulierte Freigabe-/Timeout-/IndexedDB-Fälle                                                                       | A: Geräteende/Schreibfehler; reale Geräte offen                                                                                                                                                             | A: Fehler bleiben als Teilbestand erkennbar                                                                                                               | A/B: simulierte Gast-Freigabe entzogen; keine weiteren Hintergrundaufrufe nach Erkennung, expliziter abgelehnter/erfolgreicher Retry mit gleichem Bestand          | A/B: Host-Freigabe entzogen; Teilnehmerübersicht wartet, fehlgeschlagenes Schreiben bleibt identisch wiederholbar; erneuter Export im selben Takeordner |
| Langsame/volle Ablage, Abbruch beim Schreiben | A: begrenzte, rückgelesene Schreibprüfung; tatsächliche native Arbeit nach innerem Timeout weiter gesperrt             | A: Rückstau, Dauer-/Segmentbudget und Teilbestand                                                                                                                                                           | A: Finalisierungsdeadline und kein falscher Abschluss                                                                                                     | A/B: offenes Close über Inaktivitätsfrist, keine späte Quittierung/Originallöschung; wiederholte Versuche ohne neue Schreibstreams                                 | A/B: offenes Medien-Close über Inaktivitätsfrist, Sperren bleiben bis zum tatsächlichen Ende; frischer Export aus erhaltenen Originalen                 |
| Alter / anderer Raum / fertiger Take          | A: Raumlink und Einladung müssen passen                                                                                | A: keine Fortsetzung eines alten Captureprozesses behaupten                                                                                                                                                 | A: vollständige und unvollständige Belege getrennt                                                                                                        | A: 400 Tage altes Original erneut öffnen, hasherhaltend übertragen                                                                                                 | A/B: gleicher Take/Teilnehmer bleibt zugeordnet; kein zeitgesteuertes Löschen                                                                           |
| Gast exportiert lokal vor Hostübernahme       | A/B: Host vorübergehend offline                                                                                        | Aufnahme unverändert                                                                                                                                                                                        | A/B: vollständige Gastoriginale nach lokalem Export erhalten                                                                                              | A/B: Gastbrowser neu gestartet, Host kehrt zurück; Originaltransfer bleibt möglich und wird quittiert                                                              | A/B: lokales Archiv und Hostbeleg ergeben einen Bibliothekseintrag; erneuter Gast-Export aus dem lokalen Archiv bleibt möglich                          |
| Unterbrechung bei Clock-/Ereignisdateien      | A: Inhalt-/Schema-/Clock-ID-Prüfung                                                                                    | B: tatsächliche offene OPFS-Closes bei beiden Rollen, getrennt für Clocks und Ereignisse; Reload                                                                                                            | A/B: Teilstatus mit beschädigtem Zusatzpfad bleibt erhalten                                                                                               | A/B: gültige Medien samt leerer bzw. beschädigter Zusatzdatei übertragen; Null-Byte-Medien/-Belege bleiben verboten                                                | A/B: wiederholter Teilexport; `auxiliaryIssues` nennt fehlende Metadaten, Originalreste bleiben erhalten                                                |

## Reproduktion und tatsächliche Umgebung

Der zusätzliche Modus `node scripts/recovery-smoke.mjs source-lifecycle` prüft
gezielte Schreibfehler in den tatsächlichen Recorderworkern: Gast-Audio und
Host-Video, jeweils nach bestätigten Segmenten. Die betroffene Aufnahme reduziert
ihre ursprünglichen Worker von zwei auf einen, während die gesunde Quelle weiter
Originalsegmente sichert und die gemeinsamen Capture-Tracks `live` bleiben.
Beim Audiofehler wird dessen Worklet-Graph einmal getrennt; ein Videofehler trennt
den weiter benötigten Audio-Graph nicht. Nach Stopp, Sammlung und wiederholtem
Export sind alle ursprünglichen Recorderworker beendet und zuvor bestätigte
Segment-Hashes erhalten. Der betroffene Teilnehmer bleibt unvollständig.
Automatische spätere Quellenchecks sind neue Worker und werden anhand der
ursprünglichen CDP-Workeridentitäten davon unterschieden. Beide Fälle bestanden
ohne unbehandelte Browserausnahmen oder CSP-Verstöße. Synthetische Quellen,
isoliertes OPFS, Desktop Edge; kein tatsächlicher voller Datenträger oder
physischer Geräteentzug. Dieser Recoverytreiber verwendet deaktivierte GPU und
ist kein CPU-/Thermikbenchmark.

Auf ENVY: Windows, Node **24.20.0**, Rust/Cargo **1.99.1**, Desktop Edge
**156.0.4314.58**. Der vorhandene Rust-Toolchainpfad ist
`C:\Users\Agent\.rustup\toolchains\1.99.1-x86_64-pc-windows-msvc\bin`.
Kein Compiler wurde neu installiert. Builds mit höchstens zwei Cargo-Jobs.

```powershell
# Rust-Toolchain bei Bedarf nur in diesem Shellprozess zum PATH ergänzen.
npm ci
cargo test --locked --jobs 2
cargo build --locked --jobs 2 --bin localtake-server
npx vitest run --maxWorkers=2
npm run build:client
```

Browsernachweis: Separaten lokalen Entwicklungsserver mit synthetischem
`ROOM_SIGNING_SECRET`, deaktiviertem TURN und deaktivierter Telemetrie verwenden.
Den bestehenden produktiven Dienst und `.env` nicht verändern. Vite muss auf
diesen separaten Koordinator zeigen; beispielsweise lokales Vite auf 43175 und
Testkoordinator auf 43170 mit `PUBLIC_ORIGIN=http://localhost:43175`.

```powershell
node scripts/studio-smoke.mjs http://localhost:43175/ transfer
node scripts/studio-smoke.mjs http://localhost:43175/ recovery
# Selbstständiger Lauf mit eigenen temporären Ports und Koordinatorabbruch:
node scripts/recovery-smoke.mjs restart
# Derselbe verwaltete Aufbau mit allen bisherigen Browserfällen:
node scripts/recovery-smoke.mjs
# Browserneustarts, Browser-/Rendererabbruch, Schlussoperationen und Export:
node scripts/recovery-smoke.mjs persistence
# Die Schlussoperations-/Exportfälle separat nach einer Korrektur:
node scripts/recovery-smoke.mjs finalization
# Lokaler Gast-Export, Neustart und spätere Hostübernahme:
node scripts/recovery-smoke.mjs guest-export
# Offene Clock-/Ereignis-Schreibstreams mit Reload, beide Rollen:
node scripts/recovery-smoke.mjs metadata
# Reload während Timeline-/Exportmarker-Schreiben:
node scripts/recovery-smoke.mjs export-metadata
# Native Close-Antwort über die Inaktivitätsfrist hinaus halten und spät freigeben:
node scripts/recovery-smoke.mjs storage-stall
# Simulierter Rechteentzug/-freigabe, Rendererfreeze und Hostmanifest-Retry:
node scripts/recovery-smoke.mjs permissions
# Manueller nativer Windows-Ordnerdialog; auch am 03.11.2026 noch kein erfolgreicher Nachweis:
node scripts/recovery-smoke.mjs native-folder
```

Beim interaktiven Ordnerlauf jetzt zuerst auf der sichtbaren Browserseite „Ordner
wählen“ betätigen und anschließend den ausgegebenen eigenen Testordner wählen.
Falls nach Browserneustart erneut Freigabe erforderlich ist, den sichtbaren
„Freigeben“-Button benutzen. Die Fixture ruft diese Dialogaktionen nicht mehr
vorab über CDP auf; so lässt sich das Browserfenster vor einem modalen Dialog
prüfen. Auch die Erfassung des noch dialogfreien eigenen Browserfensters wurde
in der weiteren Fortsetzung vom 03.11.2026 wegen unzureichender URL-Verifikation
durch Computer Use gestoppt. Der Lauf endete ohne Auswahl in der Frist, sein
Testordner `C:\LT155-c52e4b49` blieb leer. Die Änderung des Prüfablaufs ist kein
bestandener Wiederaufnahme-Nachweis.

Der erneute native Ordnerlauf vom 03.11.2026 eröffnete ein eigenes sichtbares
Edge-Profil und `C:\LT155-3c364af2`. Die Computer-Use-Prüfung stoppte die
Browseraktion, weil die aktuelle URL nicht zuverlässig bestimmt werden konnte.
Es wurden keine weiteren Fenstereingaben ausgeführt. Ohne Ordnerwahl lief die
Fixture in ihre Auswahlfrist und beendete ihre eigenen Dienste. Keine Aufnahme,
kein Reload-/Neustart-/Exportnachweis für diesen Lauf; die tatsächliche
Desktop-Ordnerfreigabe bleibt offen. Dies ist keine neue Browserfehlerdiagnose.

Der zweite Aufruf schließt zusätzlich Aufnahme-Tabs beider Rollen, prüft einen
konkurrierenden Tab, vergleicht persistierte Segment-Hashes, exportiert mehrfach
und ersetzt einen stillen Socket während derselben Aufnahme. Beide Läufe waren
ohne unbehandelte Browserausnahmen und CSP-Verstöße erfolgreich. Die verwendete
Diagnoseablage ist isoliertes OPFS im Entwicklungsclient; sie ist **kein Nachweis
für native Android-Ordnerfreigabe**. Aufnahmen stammen ausschließlich aus
synthetischen Quellen; echte Kamera und Mikrofon wurden nicht verwendet.

Der verwaltete Neustartlauf beendet ausschließlich seinen eigenen Koordinator
während eines Takes, startet ihn mit demselben temporären Signaturschlüssel neu
und prüft anschließend lokale Finalisierung beider Teilnehmer, unveränderte
Identitäten/Segment-Hashes und automatische Originalsammlung. Auch dieser Lauf
bestand ohne unbehandelte Browserausnahmen und CSP-Verstöße. Erwartete
`ECONNRESET`-Meldungen des Vite-Proxys beim absichtlichen Abbruch sind kein
Nachweis eines Fehlers im wiederhergestellten Medienbestand.

Der vollständige `persistence`-Lauf bestand inzwischen mit allen sechs Fällen:
reguläre Browserneustarts beider Rollen, harte Browserabbrüche mit quittierter
Wiederöffnung, Rendererabstürze beider Rollen, Host-/Gastreload bei offenem
Abschlussfile sowie Hostreload bei offenem Exportmedienfile. Keine unbehandelten
Browserausnahmen oder CSP-Verstöße. Die Fälle `finalization` und `guest-export`
bestanden außerdem als getrennte vollständige Läufe. Ein
zu kurzes Fünf-Sekunden-Fenster für das Beenden des Testbrowsers wurde auf 15
Sekunden erweitert. Windows kann für einen geschützten Edge-Hilfsprozess einen
`taskkill`-Fehler melden, obwohl der eigene Browser beendet wurde; der Treiber
verlangt den beobachteten Exit des Browserprozesses. Diese Hilfsprozesse sind
keine Aufnahmetests.

Die Reload-Fehlerinjektion hält den tatsächlichen OPFS-Schreibstream vor `close()`
offen. Nach Neuladen ist die Schreiboperation unbestätigt; vorhandene
Originalsegmente werden unabhängig davon geprüft. Leere oder ungültige
Abschlussdateien werden beim Teiltransfer nicht als gültiger Abschluss angeboten
und nicht gelöscht. Metadatenjobs und das Speichern des Abschlussbelegs haben je
30 Sekunden Zeit; nach Fristablauf endet der lokale Stop als Teilbestand.
`saved` wird erst nach erfolgreichem Abschluss-Schreiben gemeldet. Spätes
Beenden einer nativen Operation kann nicht zuverlässig abgebrochen werden.

Der vollständige `metadata`-Lauf bestand für alle vier Kombinationen aus Host/
Gast und Clock-/Ereignisdatei. Nach einem tatsächlichen Reload bei angehaltenem
OPFS-Close blieben die vorher bestätigten Segment-Hashes und der leere Zusatzrest
erhalten. Gastdaten wurden zum Host gesammelt, wiederholt exportiert und im
gemeinsamen Takeordner weiterhin als unvollständig mit `auxiliaryIssues`
ausgewiesen. Keine unbehandelten Browserausnahmen oder CSP-Verstöße. Das ist
kontrollierte Fehlerinjektion im Desktopbrowser, kein physischer Datenträgerfehler.

Sechs Modellfälle decken zusätzlich leeres, abgeschnittenes und schemawidriges
Clock-/Ereignis-JSON ab. Fehlerhafte nichtleere Zusatzdateien werden unverändert
übertragen und beim Teilexport als Fehlernachweis erhalten. Ein vorher als
vollständig geprüfter Bestand mit neuem Metadatenfehler muss erneut gescannt
werden. Eine weitere Regression verhindert, dass ein leerer Fehlernachweis
eine vorhandene nichtleere Zusatzdatei überschreibt. Null-Byte-Einträge sind nur
für `clocks/` und `events/` zulässig; ältere Clients können diesen neuen
Wiederherstellungsfall ausdrücklich ablehnen.

Zwölf Exportregressionen prüfen leeres, abgeschnittenes und schemawidriges
Export-/Timeline-JSON sowie eine Timeline mit falscher Teilnehmeridentität.
Die Wiederholungsprüfung akzeptiert nur einen gültigen Dateibeleg und eine
gültige Timeline mit passenden IDs, Vollständigkeitsstatus und Ausgabedateien.
Unbrauchbare regenerierbare Exportmetadaten werden aus bestätigten Originalen
neu erstellt. Berechtigungs-/Lesefehler bleiben Fehler und werden nicht als
beschädigtes JSON übersprungen. Ein intakter erneuter Export liest keine
Originalsegmente noch einmal.
Ein fehlender Exportmarker lässt sich nach Bereinigung der Rohsegmente aus dem
Archiv erneuern, sofern Medien und Timeline zu dessen Belegen passen. Beim
Neuaufbau einer älteren Timeline wird ihr abgeleiteter Hash vor einer möglichen
Originalbereinigung erneuert; der alte Hash darf den reparierten Bestand nicht
aus der Bibliothek verschwinden lassen.
Der vollständige `export-metadata`-Lauf bestand mit beiden offenen JSON-Closes
und einem zusätzlichen Browserneustart nach beschädigten Exportmarkern bei
bereits bereinigten Rohsegmenten. Die Archivbelege stellten die Marker wieder
her; Originalordner wurden nicht erneut angelegt. Keine unbehandelten
Browserausnahmen oder CSP-Verstöße.

Der `storage-stall`-Lauf hält getrennt das Empfänger-WAV-Close und das Close einer
Exportmediendatei über die tatsächliche 30-Sekunden-Inaktivitätsfrist hinaus offen.
Die Oberfläche beendet ihr Warten und meldet die Ablage gegenüber den Peers als
nicht bereit. Original- und gegebenenfalls Exportsperre bleiben erhalten; drei
explizite Wiederholungen erzeugen keinen weiteren Schreibstream. Nach Freigabe
des gehaltenen nativen Close bleibt der alte Ablauf abgebrochen. Ein frischer
Versuch sammelt dieselben Segment-Hashes und exportiert wiederholt im selben
Takeordner. Beide Fälle bestanden ohne unbehandelte Browserausnahmen oder
CSP-Verstöße. Die Injektion kontrolliert JavaScript-Aufrufe echter OPFS-Streams;
sie simuliert keinen nachgewiesenen physischen Dateianbieterfehler.

Der native Windows-Ordnerdialog wurde in einem getrennten Browserprofil mit
einem neu angelegten leeren Testordner vorbereitet. Computer Use beendete die
UI-Prüfung automatisch, weil die aktuelle Browser-URL für seine Freigabeprüfung
nicht hinreichend sicher ermittelt werden konnte. Daher sind weder native
Ordnerfreigabe noch Entzug/Neufreigabe durch diesen Lauf nachgewiesen. Die eigene
Testinstanz wurde beendet; eine Umgehung durch andere UI-Werkzeuge erfolgte nicht.

Der `permissions`-Lauf verwendet echte Desktop-Edge-/OPFS-Dateien mit kontrolliert
ersetzten Berechtigungs- und Datei-APIs. Vor der Korrektur versuchte die Wartung
auch nach erkanntem Rechteentzug weiter, den Ordner zu lesen. Jetzt pausieren
Hintergrundwartung, Transfer und automatischer Export bis zur Freigabe. Ein
abgelehnter Freigabeversuch ersetzt weder Ordner noch Identität. Nach 25 Sekunden
eingefrorenem Gast-Renderer und anschließender Aktivierung blieben ursprüngliche
IDs/Hashes erhalten; Freigabe, Sammlung und wiederholter Export bestanden.
Beim Host wartet die Teilnehmerübersicht während fehlender Freigabe. Nach einem
gezielt fehlgeschlagenen Speichern lässt sich dasselbe Manifest erneut sichern.
Der Nachweis ist kein Entzug nativer OS-/Android-Dateirechte.

Der erneute Beitritt derselben Identität fand außerdem einen zu früh gestarteten
Web-Locks-Aufruf: Das alte Lock war zur Freigabe aufgefordert, aber noch belegt.
`join` wartet jetzt auf dessen tatsächliches Ende. Zwei Modellfälle prüfen
erneuten Beitritt und Abbruch während dieser Wartezeit; ein echter konkurrierender
Tab wird weiterhin abgewiesen. Der vollständige Browserlauf bestand danach mit
beiden Rollen ohne unbehandelte Ausnahmen oder CSP-Verstöße.

Priorität für die weitere Phase-1-Arbeit: native Ordnerberechtigungen und die
übrigen offenen Matrixfelder, insbesondere echte Android-Lifecycle-/Dateianbieterfälle.
Fehlende reale Zugänge lassen diese Nachweise offen; nach Schließen der bekannten
frühen Kernfehler kann die unabhängige mobile Leistungsuntersuchung fortgesetzt
werden. Die native Ordnerprüfung darf auch direkt manuell über den oben genannten
Testlauf erfolgen; nur den dort frisch angelegten synthetischen Testordner wählen.

Der native Windows-Client hat zusätzlich einen System-Suspend-Adapter. Eine
erfasste Unterbrechung schließt Raum/Medien und gegebenenfalls Dateiarbeit mit
echten Joins; ein schneller anschließender Resume verliert die Unterbrechung nicht.
Raumzugang und Originale bleiben erhalten, laufende Takes sind Teilbestände.
Nach Rückkehr ist eine bewusste Wiederöffnung mit aktueller Unterbrechungskennung
erforderlich; weder Resume noch eine alte Bedienanfrage starten automatisch Raum,
Quelle oder Take. Dies ergänzt die native Lebensdauerbehandlung und bestätigt
keinen physischen Windows-/Android-/iOS-Suspend oder eine Speicherung aller vor
OS-Unterbrechung noch ausstehenden Eingaben. Einzelheiten und Nachweise stehen
in `native-clients.md` und `verification.md`.

### Web-Schreibgrenzen und Teilbestandsarchiv, ENVY 08.11.2026

Produktionscode: unveränderliches Segmentjournal vor dem Medienschreiben,
begrenzte automatische Wiederherstellung unter gemeinsamer Commit-Sperre,
Abdeckungsprüfung vor dem Raw-/Archivvergleich. 22 neue Modellfälle;
alle 369 Web-Tests in 30 Dateien bestehen (Vitest, maximal zwei Worker).
Client-Typprüfung, Vite-Produktionsbuild und Service-Worker-Bau bestehen.
Die bekannte Chunkgrößenwarnung bleibt. Kein Rust-/SDK-/Gerätebuild neu gezählt.

Sechs frische isolierte Desktop-Edge-Fälle verwenden produktive Recorder-Worker,
synthetisches Audio/Video und echte OPFS-Dateien. Host und Gast jeweils Audio
und Kamera nach tatsächlichem Medienclose/Zurücklesen vor .segment.json;
zusätzlich Host-Audio und Gast-Kamera vor Medienclose. Eine asynchrone,
workerlokale Testschranke hält genau diese Grenze; die synchrone Diagnosecallback-
Schnittstelle wurde nicht als Pause missbraucht. Vor jedem Abbruch bleibt eine
Bytekopie der untersuchten Ablage erhalten. Frische Profile und ausschließlich
eigene Loopback-Räume/Koordinatoren, keine echten Sensoren oder Lautsprecher.

Sechs geplante eigene Browserprozessabbrüche sind anhand EXE-Hash, Parent,
PID, Startzeit, Profilargument und zweier Lebenszeitbeobachtungen zugelassen.
Tatsächlicher abweichender Exit und Ende der beobachteten Lebenszeiten geprüft;
die Kills zählen nicht als bestandene Tests. 18 weitere Browserprozesse
enden normal mit Exit0; deren zuvor beobachtete Helfer erst nach Schließen
aller eigenen Profile eines Falls nachgeprüft. 4 Kandidaten wiederhergestellt,
18 zuvor bestätigte Segmente bytegleich erhalten, danach 47 verifizierte
Segmente in den unterbrochenen Teilnehmerbeständen. Beide Vor-Close-Kontrollen
bleiben unbestätigt. Alle sechs unterbrochenen Bestände bleiben Teilbestände.

Dieselbe gespeicherte Raum-/Teilnehmeridentität und Ablage werden ohne erneuten
Recorderstart geöffnet. Der andere Teilnehmer stoppt normal. Tatsächlicher RTC-
Originaltransfer erreicht done, die empfangene Hostbibliothek enthält dieselben
Segmente. Bei Gastabbrüchen schließt das den reparierten Kandidaten ein;
Hostoriginale werden lokal exportiert. Normaler Export und Wiederholung sowie
wiederholte Scans und ein weiterer Prozessneustart erhalten Originalbytes und
Änderungszeiten. Keine separate neue Zählung einzelner Netzwerk-ACK-Nachrichten
oder unabhängige visuelle Dekodierung/AV-/Farbabnahme. Der normale Produktions-
build wurde gebaut und lokal gesichert; der Browserlauf nutzt den Vite-Devclient.

Fünf frühere Browserläufe bleiben als Fehler erhalten: pausierter Worker-Start
ohne globale FileSystem-Konstruktoren (Testhook auf tatsächlichen Init-Handle
umgestellt), verlorener Archivbezug des Teilbestands (Produktfehler oben behoben)
und ein veralteter Dateihandle beim Kopieren der noch laufenden Testablage
(frische Handles, begrenzte Lesewiederholung) ein NotFound beim wiederholten Gast-Archivscan (konkurrierende Entfernung
von Prüfablagen wird jetzt idempotent behandelt; Berechtigungs-/Lesefehler
bleiben Fehler) sowie ein fehlerhafter Prozess-
lebenszeitnachweis nach einem bereits erfolgreichen Fall. Der bisherige
Prozessbeobachter folgte wiederverwendeten Parent-PIDs auch zu einem älteren
OneDrive-Prozess. Diese fremde Lebenszeit war nach dem früheren rekursiven
taskkill-Aufruf unverändert vorhanden; der alte /T-Aufruf kann daher nicht als
ausschließlich eigene Prozesse betreffend belegt gelten. Keine verifizierte
fremde Prozessbeendigung. Der Beobachter prüft jetzt an jeder Parent-/Kindkante
die Erstellungszeit. Sechs synthetische Graphfälle bestehen, ohne Prozessstops.
Der finale Browserlauf beendet ausschließlich den eigenen ChildProcess-Handle,
ohne taskkill oder rekursive Beendigung. Die gemeinsame Browserhilfe verwendet
jetzt ebenfalls diesen Weg. Ein gesonderter Lauf mit zwei frischen Profilen
beendet genau einen eigenen Browser hart; der andere bleibt bis zum normalen
Schließen mit Exit0 erreichbar. Danach sind beide beobachteten eigenen
Lebenszeiten beendet. Keine Aufnahme oder reale Sensoren in diesem Zusatzlauf.
Ein zusätzlicher Vorbereitungs-
helfer brach nach seinem Snapshot ab, weil der frühere normale Root-Exit0 noch
keinen erfolgreichen Helfer-Lebenszeitnachweis hatte. Diese frühere Nachweislücke
wird nicht rückwirkend als geschlossen behauptet. Frühere Testfehler beim Lesen
der direkten Console.Out-Ausgabe sind erhalten; der Test fängt diese Ausgabe
jetzt getrennt von der PowerShell-Pipeline auf. Die frühere Vermutung eines
Fixture-Scope-Problems war falsch und ist im finalen Nachweis korrigiert.
Die Produkt-/Unit-/Build-Eingaben bleiben nach dem finalen Build unverändert;
nur Verifikationshelfer änderten sich zuletzt: nach a8 ausschließlich der
getrennt geprüfte harte Stopp der gemeinsamen Browserhilfe und ein unbenutzter
Native-Testlabeltext. Der in der Matrix benutzte normale Stoppzweig bleibt
bytegleich (ohne Kommentare); Produkt-/Unit-/Build-Eingaben unverändert. Alles
getrennt eingefroren. 706 ausgewählte Eingaben, sechs bestehende geändert und
drei neue Prüfdateien. Native Rust-/Slint-Produkte unverändert, nicht neu gebaut.

OPFS-/Desktop-Nachweis: kein gewählter nativer Windows-Ordner, keine widerrufene
Ordnerfreigabe, kein physisches Handy, OS-Suspend/Stromausfall oder gesicherter
Browser-Flush bei Stromverlust. Noch nicht dauerhaft geschlossene Medienenden
bleiben verloren/unbestätigt. Zusätzlicher Metadaten-I/O vorhanden; neue Leistungs-
oder Wärmemessungen werden nicht behauptet. Native/Apple-/physische Edge-Nachweise
und andere offene Ticketfelder bleiben offen. Bericht
work/task155-web-segment-intent-verification.json; Gesamtauftrag weiterhin Todo.

### Web-Reparatur zweimal unterbrochen, ENVY 08.11.2026

373 Web-Tests in 30 Dateien bestehen, maximal zwei Worker. Vier neue Modellfälle
prüfen NotAllowedError und QuotaExceededError beim Reparatur-close, ein bereits
erfolgreiches close mit verlorener Rückmeldung und expliziten Activity-Abbruch
bei noch laufendem close. Der letzte Fall prüft die gesperrte vorzeitige Wiederholung,
Freigabe erst nach tatsächlicher Beendigung und bytegleiche Medien/Journale.
Das ist keine physische Ordnerfreigabe und kein UI-Abbruchbutton-Test.

Vier neue frische OPFS-/Desktop-Edge-Fälle (157.0.4341.42, headless) verwenden
synthetische Audio-/Kameraspuren und produktive Recorder/Store. Jeweils wird erst
nach dauerhaftem Medienclose vor dem Segmentbeleg abgebrochen. Beim normalen
Wiederöffnen hält eine Seitenschranke den Reparatur-Belegschluss: Host-Audio und
Gast-Kamera vor dem tatsächlichen close; Host-Kamera und Gast-Audio nach dessen
Erfolg vor der Rückmeldung an den Scan. Es folgt ein zweiter echter Prozessabbruch.
Bytekopien vor dem ersten Abbruch und während der Reparatur bleiben erhalten.
12 vorher bestätigte Segmente sind bytegleich erhalten; vier Kandidaten
nach erneutem Öffnen bestätigt, insgesamt 30 verifizierte Segmente in den
unterbrochenen Teilnehmerbeständen. Alle vier Bestände bleiben ausdrücklich partial.

Dieselben gespeicherten Raum-/Teilnehmer-/Ablageidentitäten, kein automatischer
Recorderstart. Der erste Reload publiziert partial mit Spurwarnungen; ein späterer
Reload erhält diesen Zustand und muss die flüchtige Hinweismeldung nicht wiederholen.
Take-ID und diese Warnungen geprüft. Gegenpart normal gestoppt, RTC-Originaltransfer
done und passendes Hostarchiv; normaler Export und Wiederholung, weitere Scans und
weiterer Prozessneustart erhalten Originalbytes/Änderungszeiten. Kein neuer unabhängiger
visueller/AV-/Farbdecoder-Nachweis oder Zählen einzelner Wire-ACKs.

Acht geplante eigene Root-Abbrüche sind keine bestandenen Tests. Nur der behaltene
ChildProcess-Handle nach EXE-Hash/Parent/Profil/Startzeit und zwei Beobachtungen;
tatsächlicher abweichender Exit und Ende der beobachteten eigenen Lebenszeiten.
12 weitere Browserprozesse enden mit Exit0; Helfer-Lebenszeiten nach Schließen
beider eigenen Profile geprüft. Kein rekursives taskkill oder namensbasierter Stopp.
Die frühere Prozessschutz-Korrektur aus dem vorherigen Abschnitt bleibt gültig.

Zwei frühere Läufe dieses Schritts sind gescheitert und erhalten: falscher interner
Ablagename im neuen Testhelfer, danach die falsche Erwartung einer wiederholten
flüchtigen Hinweismeldung. Letztere durch Prüfung des dauerhaften partial-Status,
Take-ID und Spurwarnungen ersetzt. Keine Produktkorrektur aus diesen Fehlern;
Produkt-, Protokoll- und Build-Eingaben unverändert. Aktuell nur eine bestehende
Testdatei geändert und ein Prüfskript ergänzt, 707 ausgewählte Eingaben. Die
373 Tests liefen gegen a1; danach nur dieses Prüfskript geändert. Finale Matrix
gegen a3, Produktionsclient/Typprüfung/SW-Bau aus dem identischen Produktstand
des vorherigen Schritts wiederverwendet, nicht neu gezählt. Vite-Devclient im Browser.

Der geplante echte Windows-Ordnerdialog wurde nicht erreicht: node_repl scheitert
dreimal mit „failed to write kernel assets … Pfad nicht finden“, einschließlich
vorgeschriebenem Retry und Kernel-Reset. Keine Windows-App-Eingaben, keine echte
Ordner-/Freigabeprüfung. Kein physisches Handy/Thermik, Apple, tatsächlicher
OS-Suspend/Stromausfall oder neuer Native-/SDK-/Gerätebuild. Zusätzliches Journal-I/O
weiter unvermessen. Geschützte Daten und ältere Testbestände erhalten, keine
manuelle Medienbereinigung oder Anhänge. Bericht
work/task155-web-repair-close-verification.json. Gesamtauftrag bleibt Todo.

### Konkurrierende Web-Reparatur in zwei Tabs, ENVY 08.11.2026

Zwei neue echte OPFS-/Desktop-Edge-Fälle (157.0.4341.42, headless, synthetisches
Audio/Kamera, produktive Recorder/LocalStore) bestehen. Host-Audio wird nach einem
eigenen Prozessabbruch mit geschlossenem Medium vor dem Segmentbeleg geöffnet.
Die Reparatur bleibt vor tatsächlichem Dateischluss angehalten; Gast-Kamera als
zweiter Fall nach bereits erfolgreichem Dateischluss vor Rückmeldung an den Scan.
Ein zweiter eigener Tab im selben Profil/Origin nutzt den normalen App-Start und
die gespeicherte Ablage. Er erhält die erwartete Meldung zur bereits verwendeten
Raumidentität, öffnet keinen konkurrierenden Raumzugang und startet keinen Recorder.
Gespeicherte Raum-/Teilnehmer-ID und isSameEntry gegen dieselbe OPFS-Ablage geprüft.

Echte Web-Locks-Abfrage beobachtet jeweils genau eine exklusive Segment- und
Dateisperre im ersten Tab. Zwei konkurrierende Scans pro Fall kehren zurück, ohne
die angehaltene Reparatur abzuwarten. Vor Close kein bestätigter Kandidat, nach
Close nur Lesen des frisch validierten kanonischen Belegs. Pro Fall exakt ein
Schreibstream/Close im Besitzer und null Beleg-Schreibstreams im konkurrierenden
Tab, auf die untersuchte Epoche und den Dateinamen begrenzt. Nach Freigabe genau
ein erfolgreicher Dateischluss, beide Sperren frei, idempotente Scans und Bytes.
Der eigene zweite Tab wird über seine zurückgegebene Target-ID geschlossen.

6 zuvor bestätigte Segmente bytegleich erhalten, zwei Kandidaten bestätigt,
insgesamt 15 verifizierte Segmente in den unterbrochenen Teilnehmerbeständen.
Beide bleiben partial. Tatsächlicher RTC-Originaltransfer done und passendes
Hostarchiv, normaler Export und Wiederholung, weitere Scans und Prozessneustart
erhalten dieselbe Identität, Originalbytes und Änderungszeiten. Keine neue unabhängige
visuelle/AV-/Farbdekodierung oder separate Zählung einzelner Wire-ACKs.

Zwei geplante eigene Root-Abbrüche sind keine bestandenen Tests; behaltene eigene
ChildProcess-Handles nach EXE-/Parent-/Profil-/Startzeitprüfung und zwei Beobachtungen,
tatsächlicher abweichender Exit und Ende der beobachteten eigenen Lebenszeiten.
6 weitere Browserprozesse enden normal mit Exit0, Helfer nach Schließen aller
eigenen Profile geprüft. Kein rekursiver oder namensbasierter Prozessstopp.
Ein früherer Lauf ist gescheitert: Der Testhelfer erwartete fälschlich, dass der
offene Chromium-.crswap-Beleg nach erfolgreichem close noch vorhanden sei.
Exakte Zwischenkopie erhalten; finale Prüfung validiert dessen Veröffentlichung
als kanonischen Beleg und nimmt keine anderen Dateien vom Erhaltungsvergleich aus.
Kein Produktfehler und keine manuelle Löschung aus diesem Versuch; null vollständige
Fälle, ein geplanter eigener Abbruch und zwei normale Cleanup-Exit0 separat erfasst.

Nur scripts/web-repair-crash-smoke.mjs um einen konfigurierten Zwei-Tab-Modus ergänzt;
keine neue Produktdatei. 707 ausgewählte Eingaben, 706 gegenüber186 unverändert.
373 Web-Tests aus186 und Client-Typprüfung/Produktions-/SW-Build aus185 anhand
identischer Test-/Produkt-/Manifest-/Lock-/Build-Eingaben wiederverwendet, nicht
neu ausgeführt/gezählt. Der bisherige Vier-Fall-Modus wurde nicht erneut ausgeführt;
sein älterer Nachweis bleibt auf dem damaligen eingefrorenen Stand. Neue Matrix a2,
Vite-Devclient. Native Rust/Slint, SDK/Geräte und APK unverändert, keine neuen Builds.

Weiterhin OPFS: kein echter Windows-Ordner/Dateianbieter/Freigabewiderruf, physisches
Handy/Thermik, Apple oder tatsächlicher OS-Suspend/Stromausfall. Die unveränderten
Windows-UI-Startfehler aus186 wurden nicht erneut in einer Schleife ausprobiert;
kein neuer Verfügbarkeitsnachweis. Keine echten Sensoren/Lautsprecher oder externen
Peers. Originale, geschützte Daten und ältere Fixture-Bestände erhalten, keine
manuelle Medienbereinigung oder Anhänge. Bericht
work/task155-web-repair-concurrent-verification.json. Gesamtauftrag bleibt Todo.

### Übergabe nach Ende nur eines Reparatur-Tabs, ENVY 08.11.2026

Zwei frische OPFS-/Desktop-Edge-Fälle (157.0.4341.42, headless, generiertes
Audio/Kamera, produktive Recorder/LocalStore) bestehen. Nach geschlossenem
Medium und eigenem Prozessabbruch vor Beleg wird die normale Reparatur im
Host-Audio-Fall vor tatsächlichem Beleg-close angehalten; Gast-Kamera nach
bereits erfolgreichem close vor dessen Rückmeldung. Ein zweiter eigener Tab
öffnet die normale App und dieselbe gespeicherte Ablage. Der doppelte
Raumzugang wird abgewiesen; zwei konkurrierende Scans pro Fall schreiben
keinen Beleg. Nur die exakt zurückgegebene Target-ID des Besitzer-Tabs wird
geschlossen, ohne den Browserprozess oder den zweiten Tab zu beenden.

Target-Inventar bestätigt: Besitzer verschwunden, Beobachter weiter vorhanden;
Browser.getVersion weiter erreichbar, eigener ChildProcess weiter lebend.
Echte LockManager-Abfragen prüfen die exklusive Raum-/Datei-/Segmentsperre
des alten Tabs und deren Freigabe. Der zweite Tab verbindet sich über den
normalen Beitritt mit denselben gespeicherten IDs und übernimmt die Prüfung.
Vor Close: ein abgebrochener alter Stream, genau ein neuer erfolgreicher
Belegstream im verbleibenden Tab. Nach Close: ein bereits erfolgreicher alter
Close und null neue Belegstreams. Keine automatische Neuaufnahme, identischer
Teilstatus und identische Take-ID/Spurwarnungen. Keine I/O- oder Gerätefreigabe
aus einem nicht mehr existierenden Renderer wird nur per Timer behauptet.

6 zuvor bestätigte Segmente bytegleich erhalten, beide Kandidaten bestätigt,
insgesamt 14 verifizierte Segmente in den unterbrochenen Beständen. Beide
bleiben partial. Alle vor der Übergabe nichtleeren Originale außer dem genau
validierten temporären Beleg behalten Bytes und Änderungszeiten. RTC-Transfer
done und passendes Hostarchiv, normaler Export und Wiederholung, weitere Scans
und Prozessneustart mit gleicher Identität und stabilen Originalen bestanden.
Keine neue unabhängige visuelle/AV-/Farbdekodierung oder separate Wire-ACK-Zählung.

Zwei geplante eigene Root-Abbrüche zur Erzeugung der Ausgangsreste sind keine
bestandenen Tests. Nur behaltene eigene ChildProcess-Handles nach EXE-/Parent-/
Profil-/Startzeitprüfung und zwei Beobachtungen; abweichender Exit und Ende der
beobachteten Lebenszeiten geprüft. 6 weitere Browserprozesse endeten normal
mit Exit0, Helfer nach Ende aller eigenen Profile nachgeprüft. Zwei einzelne
Tab-Schlüsse bei weiter laufendem Browser separat erfasst; keine Prozessabbrüche
für diese Übergaben. Keine rekursiven oder namensbasierten Prozessstops.

Nur Prüfhelfer scripts/web-repair-crash-smoke.mjs um konfigurierten Tab-Schluss
ergänzt: 707 ausgewählte Eingaben, 706 gegenüber187 unverändert. Produkt-/
Protokoll-/Test-/Manifest-/Lock-/Build-Eingaben unverändert. 373 Unit-Tests aus186
und erfolgreiche Client-Typprüfung/Produktions-/SW-Build aus185 wiederverwendet,
nicht neu ausgeführt/gezählt. Alte Reparatur-/Konkurrenzmodi nicht erneut gelaufen;
ihre Nachweise gelten für ihre damaligen eingefrorenen Eingaben. Neue Matrix a1
mit Vite-Devclient. Native Rust/Slint, SDK/Geräte und APK nicht neu gebaut/geprüft.

Beim ersten TaskBoard-Lesen war die Providerverbindung kurz geschlossen;
read-only Retry gelang. Ein Orchestrator nahm den Fehler zunächst als Taskdaten
an (TypeError), ohne Schreibaufruf. Keine Dienstneustarts oder Wartungsmutation.
Kein gescheiterter Browserlauf dieses Schritts. Weiterhin kein echter nativer
Windows-Ordner/Dateianbieter/Freigabewiderruf, physisches Handy/Thermik, Apple
oder tatsächlicher OS-Suspend/Stromausfall. Alte UI-Startfehler nicht ungeändert
wiederholt. Keine echten Sensoren/Lautsprecher, externen Peers, manuellen
Medienbereinigungen, Veröffentlichungen oder Anhänge. Bericht
work/task155-web-repair-handover-verification.json. Gesamtauftrag bleibt Todo.
