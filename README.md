# LocalTake [![Implemented with Codex](https://img.shields.io/badge/Implemented%20with-Codex-6A5ACD?logo=openai&logoColor=white)](https://github.com/openai/codex)

Ein selbst gehostetes Aufnahmestudio für Gespräche mit **2–4 Teilnehmern**. Alle sehen und hören sich im Browser, während jede Kamera und jedes Mikrofon auf dem jeweiligen Rechner separat aufgezeichnet wird. Nach dem Stopp sammelt der Host die Originalspuren automatisch für den Schnitt.

Der native Rust-/Slint-Client besitzt jetzt auch einen Android-Activity-Einstieg
und einen lokalen ARM64-APK-Buildweg. Android-Laufzeit und Medien-/Dateifreigaben
sind noch offen: [Android-Entwicklungsvorschau](docs/android-native.md).

Die lokale Aufnahmequalität bleibt unabhängig von der Qualität der Liveverbindung. Der Server koordiniert das Studio und speichert keine Audio- oder Videoaufnahmen.

![LocalTake: gemeinsames Studio im Dunkelmodus](docs/screenshots/studio-dark.png)

## Funktionen

- **Getrennte Originalspuren:** mehrere Kameras und Mikrofone pro Rechner, H.264-Video als MP4 und PCM-Audio als WAV.
- **Gemeinsames Studio:** Einladung per Link, Livevideo und Audio über WebRTC, Chat und Bildschirmfreigabe.
- **Wählbare Live-Kameraqualität:** „Live-Kamera sparsam senden“ reduziert das gesendete Livevideo. Die Originalaufnahme behält ihre gewählte Qualität; Live-Audio und Bildschirmfreigabe bleiben unverändert.
- **Aufnahme durch den Host:** gemeinsame Qualitätswahl, Start und Stopp; jeder Teilnehmer kann seine eigene Aufnahme stoppen.
- **Automatische Vorprüfung:** Quellen und Schreibzugriff werden vor der Aufnahme und nach Änderungen geprüft. Fehlende Freigaben und Gerätefehler bleiben sichtbar.
- **Wiederaufnehmbare Übertragung:** Gäste senden ihre Originale nach dem Take direkt an den Host. Prüfsummen und gespeicherte Empfangsbestätigungen sichern die Übernahme ab.
- **Ausgabe für den Schnitt:** ein Ordner je Take mit den MP4-/WAV-Spuren aller Teilnehmer und separaten Metadaten. Video wird ohne erneutes Kodieren zusammengeführt.
- **Wiederöffnen und Diagnose:** gespeicherte Raumidentität, fortsetzbare Übertragung, lokale Diagnoseberichte sowie Hell-, Dunkel- und Systemdarstellung.

## Screenshots

Studio mit Einrichtung, Teilnehmern und Chat:

![LocalTake: Studio im Hellmodus](docs/screenshots/studio-light.png)

Abgeschlossener Take mit dem Übertragungsstatus aller Teilnehmer:

![LocalTake: Aufnahmen und vollständige Sitzung](docs/screenshots/recordings.png)

Die Screenshots zeigen die tatsächliche Oberfläche mit synthetischen Kamera- und Tonquellen und fiktiven Teilnehmern.

## Voraussetzungen

- **Desktop-Chrome oder Microsoft Edge** mit WebCodecs und File System Access API.
- **HTTPS oder localhost**, damit Kamera, Mikrofon und Aufnahmeordner verfügbar sind.
- **Kopfhörer** und ein lokaler Aufnahmeordner mit ausreichend freiem Platz.
- Für die Entwicklung: **Node.js ab 22.19, npm und Rust ab 1.90 mit Cargo**. Docker baut den Client mit Node.js 24 und den Server mit Rust; das Laufzeitimage benötigt kein Node.js.

Der native Rust-/Slint-Client benötigt **Rust ab 1.92 und die Plattformtoolchain**.
Seine Oberfläche folgt den Begriffen des Webclients: „Studio“ (Raum öffnen; im Raum
Bühne mit Raster/Fokus und eigenem Bild, Live-/Aufnahmesteuerung, „Teilnehmer und
Chat“), „Einrichtung“ (Aufnahmequalität, Quellen, Live und Vorschau, Bildschirm,
Raumaudio, Speicher, Originalmaske) und „Aufnahmen“ (Bestände, Export, Prüfungen).
Seltene Aktionen stehen im „Menü“. Messung, Vergleich und Grenzen:
[`docs/ui-review.md`](docs/ui-review.md).
Die erste Windows-Vorschau unterstützt Räume, Chat und Wiederverbindung mit
gespeichertem Zugang sowie direkte RTC-Datenkanäle mit abgewartetem Abbau und
Wiederaufbau einzelner Links. Der gemeinsame Kern misst den Raumzeitbezug zum
Koordinator; die Oberfläche zeigt dessen geschätzte Unsicherheit. Geräteverzögerungen
sind damit noch nicht gemessen. Nach ausdrücklicher Wahl und Prüfung einer lokalen
Originalablage übernimmt der Host Originale direkt über RTC. Native Gäste senden
eigene gesicherte Bestände an den aktuellen Host. Datei-/Inventarbelege und
Zielbelege ermöglichen die Wiederaufnahme nach Prozessneustart; native Originale
bleiben auch nach Bestätigung erhalten. Die Ordnerwahl wird gespeichert;
Ohne freigegebene Kamera oder freigegebenes Mikrofon bleibt Medienbereitschaft falsch. Ein separater Transportversuch prüft synthetisches
Opus-Audio und VP8/H.264. Der normale native Audiopfad sendet nach ausdrücklicher
Freigabe während der Aufnahme Opus (Mono, 48 kHz, 48 kbit/s Zielbitrate).
Windows bietet zusätzlich ausdrücklich einschaltbaren Opus-Audioempfang über die
Standardausgabe für Kommunikation; nach jedem Raumöffnen stumm. Ein begrenzter
adaptiver Vorpuffer und eine langsame Taktanpassung federn Ankunfts- und
Taktschwankungen ab. Windows empfängt zusätzlich bis zu drei H.264-Baseline-Kameras
bis 1280×720. Die pausierbare
Anzeige verwendet kleine Bilder bis 320×180 und 10 Bilder/s je Quelle.
Die Kacheln zeigen den Teilnehmernamen und den gemeldeten Verbindungsstatus.
Bildschirm, Export und andere
Plattformadapter sind noch offen. Ein optionaler Kernbaustein schreibt F32-WAV-/H.264-MP4-Segmente mit
Hashprüfung, Abschlussprüfung und Wiederherstellung nach Prozessabbruch.
Ein Windows-H.264-Codecadapter ist mit synthetischen NV12-Bildern und unabhängiger
MP4-Dekodierung geprüft. Ein separater Medienworker verbindet gemessene
Take-Zeitpläne, Encoder und segmentierte Ablage. Der Raumkern steuert einen
optionalen Recorder nun asynchron über das bestehende Koordinatorprotokoll;
Wiederverbindung, verlorener Stop und geordneter Abbau sind mit synthetischer
Quelle geprüft. Der Windows-Client bietet mehrere Kamera-/Mikrofonfreigaben sowie Vorbereiten/Stop.
Die Freigabe erfolgt vor dem Raumbeitritt und bleibt nur im Arbeitsspeicher.
Beim Vorbereiten öffnet ein eigener asynchroner MF-Quellenadapter ausschließlich
die gewählte Kamera in direktem NV12, 30 fps und der Hostqualität; kein stiller
Formatwechsel. Dieser Sensorpfad ist implementiert/kompiliert, noch nicht mit
einer realen Kamera abgenommen. Automatische Tests bleiben synthetisch.
Ein gemeinsamer Aufnahmebesitzer hält jetzt alle Spurwriter bis zum tatsächlichen
Join und veröffentlicht erst danach den Aufnahmeabschluss. Ein separater
F32-WAV-Worker erhält unabhängige Sampleclocks; Video und zwei verschiedene
Audioformate werden synthetisch gemeinsam geprüft. Ein separater Windows-WASAPI-
Mikrofonadapter verhandelt das tatsächliche Eingangsformat und bindet Gerätecounter/
QPC an WAV und Aufnahmebesitzer. Ereignis-/Puffer-/Abbaupfade werden synthetisch
geprüft; kein reales Mikrofon wurde geöffnet. Slint und Raumadapter unterstützen
jetzt bis zu acht ausdrücklich ausgewählte Kameras/Mikrofone, auch reine Audioräume.
Freigaben/IDs bleiben im Arbeitsspeicher, der Raum hält sein festes Quellenlayout.
Fehlerhafte Spuren bleiben als Teilbestand erhalten; gesunde laufen bis zum Stop weiter.
Frisch aufgenommene MP4-/WAV-Spuren sind in gemischten Web-/Native-Räumen in
beiden Transferrichtungen mit Prozessabbruch und Wiederaufnahme geprüft.
Diese synthetische Loopback-Prüfung pausiert Live-Medien und den automatischen
Webexport; sie ersetzt keine Sensor-, Netz- oder Exportabnahme.
Lese-/Empfangsworker sind mit Raumautomat und Oberfläche verbunden. Für die
Windows-Ordnerwahl ist ein Systemdialog angebunden; Auswahl eines Unicodepfads,
Abbruch und Wiederöffnung nach Neustart sind am Windows-Client geprüft.
Andere Plattformadapter verwenden vorerst das Pfadfeld.
„Geräte anzeigen“ listet unter Windows Audioeingänge/-ausgänge mit gespeichertem
Standardformat sowie Kameras auf. Die Abfrage startet keine Medienquelle;
Kamera-/Audioformate werden erst nach Freigabe beim Vorbereiten geprüft. Während
der Aufnahme zeigt Slint die erste freigegebene Kamera mit einer pausierbaren
lokalen Vorschau. Sie verwendet dieselbe Quelle, begrenzte kleine Bilder und
verändert keine Originalspuren. „Erste Kamera live senden“ gibt vor dem Raumöffnen
zusätzlich den Kameraausgang an die Raumteilnehmer frei. Pause/Fortsetzen bleibt
auch bei getrennter Signalisierung lokal bedienbar. Dieselbe Capturequelle speist
einen eigenen, für alle Empfänger geteilten Liveencoder mit höchstens 640×360,
15 Bildern/s und 750 kbit/s Zielbitrate; Originalqualität und Originalwriter bleiben
getrennt. Der zusätzliche Encoder kostet Rechenzeit; eine Energie-/Wärmeersparnis
ist damit nicht nachgewiesen. Die Freigabe gilt nur in dieser Anwendungssitzung.
„Erstes Mikrofon live senden“ gibt getrennt den ersten Mikrofoneingang während
der Aufnahme frei. Sein begrenzter Livepfad mischt dessen Kanäle auf Mono und
filtert auf 48 kHz und kodiert gemeinsam für alle Peers mit Opus;
WAV-Originale behalten Eingangsrate, Kanäle und Samplewerte.
Audio und Kamera lassen sich unabhängig pausieren. Vorschau und Live vor Aufnahmestart,
Bildschirm,
native Videowiedergabe, Hotplug und laufender Quellenwechsel bleiben offen.
„Raumaudio hören“ öffnet die Windows-Standardausgabe für Kommunikation erst nach
deinem Einschalten, unabhängig von Originalablage und Aufnahme. Kopfhörer nutzen;
Echo-/Rauschverarbeitung und adaptive Jitter-/Driftkorrektur bleiben offen.
Start, Nachweise und Paritätsmatrix:
[Native Clients](docs/native-clients.md).

Unter Windows einen kurzen Basispfad wie `C:\LocalTake` wählen: Browser und temporäre Schreibdateien können an der Windows-Pfadgrenze scheitern. Ordner mit aktiver Cloud-Synchronisierung möglichst vermeiden. Browser ohne native Ordnerfreigabe sind derzeit kein unterstützter Aufnahmeweg; die alternative Browserablage ist deaktiviert.

## Lokal starten

```sh
git clone https://github.com/PaulFreund/LocalTake.git
cd LocalTake
npm ci
cp .env.example .env
node -e "console.log(require('node:crypto').randomBytes(32).toString('hex'))"
```

Unter PowerShell entspricht `Copy-Item .env.example .env` dem Kopieren. Eine bereits vorhandene `.env` behalten. Den erzeugten Zufallswert in `.env` als `ROOM_SIGNING_SECRET` eintragen und anschließend starten:

```sh
npm run dev
```

Das Studio ist unter **http://localhost:43171** erreichbar. Der Koordinator lauscht lokal auf Port `43170`; Vite leitet API und WebSocket dorthin weiter. Bei anderen Ports auch `PUBLIC_ORIGIN` passend setzen. Kein `NODE_ENV=development` in die `.env` schreiben, da dies den Produktionsbuild beeinflusst.

## Einen Take aufnehmen

1. Aufnahmeordner freigeben, Namen eingeben und einen Raum mit eigenem Raumnamen erstellen.
2. Über **Einladen** den Raumlink teilen. Gäste öffnen ihn, wählen ihren Namen und geben ihren eigenen Aufnahmeordner frei.
3. Kameras und Mikrofone in der Einrichtung auswählen. Weitere Quellen lassen sich über **+ Kamera** und **+ Mikrofon** hinzufügen. Die automatische Vorprüfung abwarten und die Aufnahmefreigabe kontrollieren.
4. Der Host wählt die Qualität und startet die gemeinsame Aufnahme. Mikrofon stumm und Kamera aus wirken auch auf die Originalspuren.
5. Nach dem Stopp die Browser geöffnet lassen, bis die Übertragung beim Host vollständig ist. Nach Unterbrechungen denselben Raum erneut öffnen und den Ordner freigeben.
6. Unter **Aufnahmen** den Take prüfen und bei Bedarf erneut exportieren. Die Dateien liegen unter `<Raumname>/Aufnahme-<Datum_Uhrzeit>-<ID>/`; Datum und Uhrzeit im Ordnernamen verwenden Europe/Berlin.

**Aufbewahrung:** Fertige Aufnahmeordner bleiben erhalten. Temporäre Prüfdateien werden nach ihrer Verwendung entfernt. Vollständige lokale Originalsegmente werden erst nach bestätigter Übertragung beziehungsweise verifiziertem Export bereinigt. Ausstehende und unvollständige Originale haben kein automatisches Ablaufdatum. Den Aufnahmeordner zusätzlich sichern; Browserfreigabe und Backups bleiben Verantwortung des Benutzers.

**Bei Verbindungsproblemen:** Solange der Tab und die Aufnahmegeräte weiterlaufen, zeichnet jeder Rechner auch ohne Internet lokal weiter auf. Livecall und Dateiübernahme können pausieren; die Verbindung wird automatisch neu aufgebaut. Ein Neuladen beendet dagegen die laufende Aufnahme dieses Geräts. Bereits bestätigte Segmente bleiben als Teilbestand erhalten, der noch ungesicherte Schluss kann fehlen. Denselben Raum im selben Browserprofil öffnen und denselben Aufnahmeordner wieder freigeben, um vorhandene Daten weiter zu übertragen; eine unterbrochene Aufnahme wird nicht nahtlos fortgesetzt.

## Selbst hosten

Die mitgelieferte Compose-Konfiguration startet die Anwendung hinter Caddy mit HTTPS. Ein optionaler, authentifizierter TURN-Dienst hilft bei Verbindungen zwischen restriktiven Netzen.

Die vollständige Einrichtung mit Domain, unabhängigen Zufallsschlüsseln, Ports und Diagnoseoptionen steht in **[deploy/README.md](deploy/README.md)**. Alle Domains und Adressen in den Beispielen sind Platzhalter oder lokale Testadressen. Eigene Zugangsdaten und Instanzkonfiguration gehören außerhalb des Repositorys.

## Entwicklung

```sh
npm test
npm run typecheck
npm run build
npm run format:check
npm audit
```

`npm start` baut bei Bedarf den Rust-Dienst im Releaseprofil und startet ihn. Ein bereits gebauter Server lässt sich direkt mit `target/release/localtake-server` starten, unter Windows mit `.exe`. Für einen lokalen Test des Builds `PUBLIC_ORIGIN=http://localhost:43170` setzen; Produktion erfordert `NODE_ENV=production`, HTTPS und einen dauerhaft gespeicherten zufälligen Signaturschlüssel.

| Bereich              | Technik                                                                |
| -------------------- | ---------------------------------------------------------------------- |
| Oberfläche           | Vue, TypeScript, Tailwind CSS, shadcn-vue / reka-ui                    |
| Aufnahme             | WebCodecs, AudioWorklet, Mediabunny, File System Access API            |
| Live und Übertragung | WebRTC-Mesh und DataChannels mit STUN/TURN                             |
| Koordinator          | Rust, Axum, Tokio und WebSocket; flüchtiger Raumzustand ohne Datenbank |
| Betrieb              | Docker, Caddy, optional coturn                                         |

## Stand und Grenzen

LocalTake ist ein experimentelles Aufnahmestudio. Automatisierte Tests und synthetische Browserprüfungen decken Aufnahme, Export, Wiederverbindung und Übertragung ab. Sie ersetzen keine Abnahme der eigenen Geräte, Netze und Aufnahmedauer. Vier reale Rechner, lange Mehrkameraaufnahmen, Mehr-Gigabyte-Exporte und physische Latenzmessungen bleiben eigene Systemtests. Netzwerk- oder Browserausfälle können ungesicherte Aufnahmeenden verlieren; bestätigte Segmente werden getrennt gespeichert.

Raumlinks sind Zugangsberechtigungen und sollten vertraulich geteilt werden. Es gibt keine Benutzerkonten oder vorgeschaltete Administratoranmeldung: Jeder mit Zugriff auf die Instanz kann einen Raum erstellen. Optionale Serverdiagnosen können IP-Adressen und Browserinformationen enthalten. Details stehen in der [Architektur](docs/architecture.md) und der [Telemetriedokumentation](docs/telemetry.md).

## Weitere Dokumentation

- [Prüfstand und reproduzierbare Prüfungen](docs/verification.md)
- [Rust-Koordinator, Kompatibilität und RAM-Prüfung](docs/server-rust.md)
- [Anforderungen und offene Abnahme](docs/acceptance.md)
- [Architektur](docs/architecture.md)
- [Aufnahmeformat, Wiederherstellung und Export](docs/recording-format.md)
- [Wiederaufnahmematrix und noch offene Unterbrechungsfälle](docs/recovery-matrix.md)
- [Implementierungsplan und Systemtests](docs/implementation-plan.md)
- [Herkunft und Lizenzen der UI-Komponenten](apps/client/src/ui/NOTICE.md)
