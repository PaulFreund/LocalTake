# Android-Screen: Live-/Originalfreigabe und Raumabschluss

TASK-0155 /388, 13.11.2026. Lokale Vorschau, unabhängiges Raum-Live und optionale Originalaufnahme verwenden denselben verwalteten Projektionsbesitzer. Jede neue Android-Auswahl benötigt neue ausdrückliche Freigaben für ihre jeweilige Rolle.

## Bedienung und feste Spur

1. Vor dem ersten Raumöffnen wird die Android-Auswahl ausdrücklich geöffnet. Das vorbereitete SDK startet keine Originalaufnahme. Lokale Vorschau ist optional und gesondert zu starten.
2. Die Checkbox „Screen live im Raum erlauben“ kann die vorbereitete Quelle allein für Live registrieren. Diese Lease hat keine Originalfreigabe, reserviert keinen Screen-Originalplatz und erscheint nicht im Original-Spurenplan. Vor der Raumübergabe muss eine laufende Vorschau ihre tatsächliche Pause/Drain bestätigen.
3. Wer zusätzlich Screen-Originale möchte, bestätigt vor dem Raumöffnen gelieferte SDR-Bildpuffer sowie deren Fertigstellungszeit und betätigt die Originalfreigabe. Derselbe SDK-Besitzer kann so beide Rollen erhalten. Unbekannte HDR-Umsetzung und fehlende ursprüngliche Inhaltszeit bleiben ausdrücklich benannt. Bestätigungen gelten nur für die aktuelle Auswahl. Im geöffneten Live-only-Raum kann kein neuer Originalplatz ergänzt werden.
4. Der Raum bindet den festen Instant und genau die Lease. Ein kurzer Konstruktionsauftrag übernimmt den bestehenden Owner und erstellt den Channel außerhalb von Main. Identität, Rolle, Revision, Raumursprung, Geometrie und Verfügbarkeit müssen passen. Bei fehlgeschlagenem Threadstart bleibt der Owner im UI-Besitz für den normalen Abschluss.
5. initial_android_sources wartet nur bei reserviertem Originalplatz auf dessen Quelle. Live-only lässt andere Originalquellen unmittelbar vorbereiten; Screen-Live bleibt während ihres Takes eigenständig. Der Originalverbraucher einer zusätzlich freigegebenen Screenquelle startet erst am geplanten Take-Termin. Ein verbrauchter Channel wird nicht erneut aktiviert.
6. Widerruf und neue Android-Auswahl warten auf SDK-/Produzenten-/Codec-Joins und den Java-Dienstabschluss. Die neue Lease hat eine neue Revision, denselben Raumursprung und keine übernommene Livefreigabe. Bei einem festen Originalplatz sind SDR-/Zeitbestätigungen und Originalfreigabe erneut erforderlich; bis dahin bleibt dessen Ersatz unkonstruiert. Bei Live-only bleibt auch der Ersatz ohne Originalrolle. Ein Abbruch entfernt keine früheren Originaldateien.

Geometrie, Qualitätsgrenzen, Farbprüfung, begrenzte NV12-Kopien/Holds, Rohzeitfakten und 166-Byte-SEI für Originale gelten gemäß [Originalpfad](android-screen-originals.md) und [Recorder](android-screen-recorder.md). Originalfreigabe und Livefreigabe sind getrennt.

## Abschluss und neue Auswahldialoge

Stand439: Nur die exakt von dieser Oberfläche angeforderte, tatsächlich noch
offene Systemauswahl ohne SDK-/Konstruktions-/Channelbesitzer erhält eine eigene
Aktivitätssperre. Sie sperrt neue Kern- und Medienaktionen, erhöht jedoch nicht
die Hintergrundgeneration und schließt den Raum nicht. Kamera und Wiedergabe
behalten ihre Pause-Abschaltung. Mikrofonstreams prüfen zusätzlich eine
Activity-Epoche vor und nach dem Lesen; auch ein kurzer Pause/Resume-Wechsel
macht den alten Stream ungültig. Permission-Status allein erlaubt keine Aufnahme.
Stop, Fensterverlust, Destroy oder eine weitere gewöhnliche Pause bleiben echte
Unterbrechungen, schließen auch die vorgemerkte Auswahl und verlangen nach
Abschluss ein bewusstes Raumöffnen. Ein spätes Dialogergebnis ist kein Reopen.

Android unterscheidet eine noch sichtbare pausierte Activity von einer gestoppten
Activity. Ein halbtransparenter Systemdialog kann allein Pause auslösen:
[Activity-Lifecycle](https://developer.android.com/guide/components/activities/activity-lifecycle).
Der Projektionsdialog liefert sein Ergebnis an die anfordernde Activity:
[MediaProjectionManager](https://developer.android.com/reference/android/media/projection/MediaProjectionManager).
Diese begrenzte Ausnahme folgt der eigenen ausstehenden Anfrage, nicht einem
allgemeinen Zeitfenster oder dem Verlust des Fensterfokus. Normaler SDK-Nachweis439-A2:
zwei Quellen im selben Raum, dekodierte Webbilder vor/nach neuer Auswahl,
Abbrechen ohne Trennung und Home mit anschließendem bewussten Reopen-Erfordernis.
Beide SDK-Besitzer verwenden denselben Raumursprung. Die neue Auswahl übernimmt
keine Livefreigabe. Das alte sichtbare Häkchen blieb jedoch wegen einer durch
Benutzereingabe überschriebenen Einweg-Bindung stehen. Die produktive Checkbox
erhält deshalb eine durchgehende Zweiweg-Bindung; ein echter Pointer-Test prüft
Backend-Widerruf und genau eine frische Benutzerfreigabe. A3-Build/SDK-Prüfung
dieser zusätzlichen Anzeigeänderung sind jetzt bestanden: Nach Verwerfen ist
das Häkchen leer, nach der zweiten Systemauswahl bleibt es leer und genau ein
neuer Klick startet wieder dekodiertes 202×360-Webvideo im selben Raum.
Gesicherte Zähler: 119/7 und 151/4 Bilder/verworfen in getrennten Abschnitten;
dies ist keine zugesicherte Bildrate. Die Zweiweg-Bindung erhält die Verbindung
auch nach Benutzereingaben, siehe [Slint-Bindungen](https://docs.slint.dev/latest/docs/slint/reference/language/two-way-bindings/).
Der anschließende System-Widerruf beendet Projektion, Display, Dienst und beide
SDK-Besitzer bei laufender App; das Häkchen ist wieder leer. Fünf Raumdateien
bleiben bytegleich. Beleg: `work/task155-turn439-android-a3-runtime-result.json`.

Main behält Owner, Konstruktionsauftrag und Channel bis zu ihren tatsächlichen Joins. Im normalen Ablauf joint es einen Thread erst nach dessen Ende oder übernimmt ein bereits tatsächliches Joinergebnis. Ein laufender fremder Join blockiert Main nicht. SDK-/Produzenten-Join ersetzt die separate Java-Freigabe nicht.

Der genaue positive Request-Token bleibt an die ursprüngliche Activity gebunden. Phase 0 von ScreenConsent.status bestätigt die Entfernung aus ihrer Registry. ProjectionLease.retirable verlangt bei angefordertem Dienst serviceGone und bei beanspruchtem SDK sdkClosed. Ein Timeout oder SDK-Join allein bestätigt das nicht. close_android_sources hält den Raumbesitzer bis zu beiden Nachweisen; beim normalen Appschluss bleibt Main aktiv.

Der positive neue Android-Request und seine Registrierung im Raum werden mit close_android_sources unter demselben Auswahlmutex serialisiert. Der Request postet nur die Auswahl; unter dem Mutex wird kein SDK geöffnet oder gejoint. Die neue Lease hat zu diesem Zeitpunkt noch keine Originalfreigabe und gegebenenfalls noch keinen SDK-Besitzer. Auch sie gehört aber bereits zum Raumabschluss. Wird die Anfrage abgewiesen, bleibt die vorige bereits freigegebene Lease erhalten; es wird kein neuer Dienstabschluss erfunden. Wechselt Shutdown während des Postens unabhängig vom Mutex, bleibt der positive Request registriert, wird geschlossen und wartet auf die echte Rücknahme. Späte Ergebnisse dürfen keine neue Quelle mehr veröffentlichen.

Android darf die Activity für den eigenen Auswahldialog vorübergehend pausieren. Dieser noch unbeanspruchte Request bleibt erhalten, und ein bereit gemeldetes SDK wird vor Resume nicht beansprucht. Nach beanspruchtem SDK-Besitzer widerruft eine Lifecycle-Unterbrechung die Auswahl, auch wenn der Besitzer bereits im Konstruktionsauftrag oder Channel liegt. Resume erteilt keine neue Erlaubnis. Bei bereits beendeter Ereignisschleife joint finish_session weiterhin alle nativen Besitzer und markiert main_ended; Java hält Restautorität bis onDestroy. Dieses settled ist ausdrücklich kein released und erlaubt keine neue Auswahl im selben Raum.

## Live im Raum und Übergabe zur Originalaufnahme

Die Checkbox „Screen live im Raum erlauben“ erteilt eine eigene Erlaubnis für die aktuelle Android-Auswahl. Sie kann vor oder während des Takes gesetzt und widerrufen werden. Bei bestehender Freigabe pausiert bzw. startet die gesonderte Raumaktion den Livekanal mit einer neuen Raumrevision. Originalfreigabe und Originalaufnahme bleiben davon unabhängig. Eine neue Android-Auswahl übernimmt keine Liveerlaubnis; spätes UI-Eingreifen während des Abschlusses darf sie nicht wiederherstellen.

Vor Prepare leiht sich der Raumproduzent einen qualifizierten Latest-Verbraucher desselben SDK-Besitzers und verwendet dafür einen eigenen begrenzten Live-Worker. Prepare beendet dessen Publikation und wartet außerhalb von Main auf tatsächliche SDK-Pause/Drain und Codec-Destruktion. Erst danach wird der Originalverbraucher reserviert und Prepared gemeldet. Live pausiert während dieser Übergabe bis zum geplanten Originalstart.

Bei einer zusätzlich als Original freigegebenen Screenquelle wird ein getrennter Live-Worker beim Vorbereiten des Takes angelegt, öffnet ohne Livefreigabe aber keinen Codec und nimmt keine Livebilder an. Er verwendet denselben SDK-Besitzer und die bestätigten Originalkopien; eine zweite Projektion wird nicht geöffnet. Die unabhängige begrenzte Übergabe reduziert auf höchstens 640 × 360, 15 Bilder/s und 750 kbit/s. Ein kleiner aktueller Frame kann nach 500 ms für einen stehenden Bildschirm wiederholt werden; nach jeweils zwei Sekunden fordert der Worker ein Schlüsselbild an. Fertigstellungszeit und exakte Raumrevision sperren Bilder vor Aktivierung bzw. aus einem widerrufenen Epoch. Livezeit ist Raum-Präsentationszeit, keine Umetikettierung roher Image-/Fence-Zeit.

Originalqualität, Rohzeitfakten, Intervall-/SEI-Verträge und Writer bleiben erhalten. Livefehler gelangen nur in den Livezustand. Auch bei blockiertem Encode oder Verwerfen können Original-Worker und Archiv abschließen; der Recorder wartet anschließend weiter auf den tatsächlichen Live-Join. Nach einem gemeldeten Codecfehler sperrt der Worker die fehlgeschlagene Revision und nimmt für sie keine weiteren Bilder an. Ausdrücklich pausieren und fortsetzen oder die Livefreigabe widerrufen und erneut erteilen. Der Fehlertext nennt diese Aktionen. Die Wiederanlage wartet auf den tatsächlichen Codec-Abschluss; eine Originalaufnahme läuft währenddessen getrennt weiter. Eine alte verspätete Fehlermeldung darf neuere Bilder und ihren Status nicht löschen. Ein Threadpanic bleibt terminal und schließt den Worker. Raum-Live ist mit und ohne Originalfreigabe möglich. Live-only durchläuft niemals die Originalbindung. Auch dieser Livepfad verwendet die vorhandene qualifizierte SDR-Konvertierung und verifizierte Fertigstellungsfakten, ohne eine Originalbestätigung zu erfinden.

## Nachweise und Grenzen

Stand 13.11.2026, TASK-0155 /389. Vier isolierte Web-/Native-Sitzungen mit je zwei Teilnehmern bestehen auf dem aktuellen A2-Teststand. Ein neuer Android-Live-only-Fall prüft beide SDP-Rollen bis zu echten Browserpixeln. Der vorhandene Mischaufnahmefall prüft beide Hostrollen mit Teiltransfer, später Medienfreigabe und Export. Dies sind begrenzte Integrationsnachweise, keine vollständige Plattform- oder Geräteabnahme.

| Plattform | Letzter tatsächlicher normaler Build | Implementierung und belastbarer Nachweis | Weiter offen |
| --- | --- | --- | --- |
| Windows x64 | Debug388-A4, fünf Cargo-Warnungen; Programm und Produktionsquellen unverändert erhalten | Gemeinsamer Raum-/Medien-/Original-/Transfer-/Exportpfad.389-A2: echte H.264-/Opus-Dekodierung und je sechs exportierte Mediendateien pro Hostfall; Originale und wiederholte Exporte bytegleich | Physische Sensoren/Ausgabe, WAN/TURN, 3–4 Teilnehmer, Geräte-/UHD-/Dauerlast und Releaseabnahme |
| Android ARM64 | Unsignierte normale APK388-A4,19 Rust-/drei Java-Optionswarnungen; gleiche Produktionseingaben, nicht neu gebaut oder installiert | Normale Vorschau, Original-/Livefreigaben, Austausch und Lifecycle bis388 umgesetzt.389: synthetisches Android-SDK/Java, realer Reader/Owner/NV12, Windows-Encoder und Core-RTC bis zum unveränderten Webdecoder | Tatsächliche Android-Projektion/MediaCodec, UI-/Geräte-/Hintergrundabnahme und vollständige gemischte Plattformläufe |
| macOS arm64 | Debug377,26 Warnungen; SDK27.2/min12.0, älterer Quellenstand | Normale Medien-/Screenpfade, SDR-UHD-Originale375 und eigenständige Vorschau377 implementiert; bisherige portable und Apple-Buildbelege behalten ihre Herkunft | Aktueller Apple-Build und echte UI-/TCC-/Sensor-/Ausgabe-/Schlaf-/Mischsitzungsabnahme |
| iOS arm64 | Unsigniertes iPhoneOS-Debugpaket378,75 Rust-Warnungen; SDK27.2/min17.0; Simulator371 separat | Normale Audio-/Kamerapfade, festes Portrait-UHD376 und ausdrücklich gewählte automatische Orientierung378 implementiert. Winkel friert für den Raum ein | Aktuelle Geräte-/Orientierungs-/Routen-/Dateidialog-/Lifecycle-/Mischsitzungsabnahme; Simulator ist kein Gerät |

Der neue Android-Fall erzeugt qualifizierte 64×64-SDR-Bilder im synthetischen !Send-SDK und durchläuft tatsächlichen Reader, SDK-Besitzer, gedrosselte Konvertierung, bestehenden Windows-H.264-Encoder, Raumakteur, RTC und Produktions-Webdecoder in Edge157.0.4341.46. In beiden SDP-Rollen: blau dekodiert, nach Widerruf600ms kein Bildfortschritt, nach ausdrücklicher neuer Freigabe grün und nach echtem RTC-Neuaufbau erneut grün. Jeweils ein SDK-Besitzer, zwei Verbraucherstarts und eine bestätigte Pause; tatsächliche Joins. Keine Originalfreigabe oder Screen-Originalspur, kein Kamera-/Audio-Live. Ein Raum ganz ohne Originalquellen meldet den Originalrecorder weiterhin korrekt als nicht verfügbar. Der Android-Hardwarecodec und normale Android-Main/Java wurden hier nicht ausgeführt; ihre getrennten früheren UI-/Abschlussprüfungen bleiben bestehen.

Der bestehende Mischaufnahmefall läuft zusätzlich mit nativen und Webhosts. Eigene WGC-Testfenster, synthetische Kamera/Mikrofone und Web-Canvases/Oszillator ergeben echte AVC-/PCM-Originale. RTC-Neuaufbau erhält den laufenden Take; tatsächlicher Teiltransfer hat einen bestätigten Commit,13 beziehungsweise10 Dateien werden wiederverwendet. Späte private Core-Medienfreigabe baut RTC automatisch neu, ohne gespeicherten Take, Identität, exklusive Lease oder Originalbytes zu ändern. Das erweitert keine normale UI-Freigaberegel. Abschließendes ACK, je sechs tatsächlich dekodierte Exportmedien sowie bytegleicher Wiederholungsexport beim jeweiligen Host bestehen. TURN ist aus; lokale Koordinatoren, frische Profile und stumme Ausgabe. Keine physischen Sensoren, fremden Fenster oder externen Teilnehmer.

Beide gezielten Rusttests, beide Node-Treiber und alle vier Sitzungen haben Exit0. SDK/Java im neuen Fall sind synthetisch; Encoder und Webdecoder sind echt. Inventar1394 enthält alle1393 bisherigen Namen und einen neuen ausdrücklich optierenden Test.379 alte Testdateien und der alte UI-Fixturekörper bleiben bis auf Modulimporte exakt; Fristen und Ignore-Regeln unverändert. Die272 gezielten Erfolge388 werden nicht als neue Läufe gezählt. Zwei anfängliche Test-Compileprobleme (lexikalisches Makro, privater SDK-Trait) wurden innerhalb der Testmodule behoben; Produktionscode unverändert. Normale Windows-/Android-Artefakte388 sind weiter bytegleich; alle neuen/geänderten Testdateien fehlen in beiden normalen Compilerabhängigkeiten.

Gesamtauftrag weiter Todo. Nächster unabhängiger Schritt: gemischtes Mesh mit3–4 Teilnehmern und mehreren Medienrollen unter erzeugter Last, Teilnehmerverlust und Neuaufbau prüfen. Die vollständige native Geräte-/UHD-/Dauerlast-, WAN/TURN- und Release-/Archivabnahme bleibt offen. Die gestrichenen Web-Handy-/Wärmetests bleiben gestrichen. Details: work/task155-turn389-media-interop-audit.json und work/task155-turn389-checkpoint.json.1114 Quellenpins; .env, Cargo.lock, Originale und frühere Artefakte erhalten. Keine Installation, Signierung, Veröffentlichung oder Anhänge.
