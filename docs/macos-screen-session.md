# Private macOS-Screen-Steuerung

Stand: TASK-0155, Fortsetzung 226. Session verbindet die vorhandene [Source/Control](macos-screen-source.md) mit dem [Live-Encoderbesitzer](macos-screen-live.md). Die gemeinsame Lebensdauer ist implementiert; tatsächliche Apple-Kompilierung und Abnahme, private Picker-Steuerung und normale UI bleiben offen. Keine reale Quelle oder Oberfläche wurde gestartet.

## Explizite Vorbereitung und Start

Der native Einstieg übernimmt eine bereits gewählte Selection, die ausdrücklich aktivierte Screen-Freigabe, Plan, exakte Encoder-Settings, denselben Instant-Ursprung und MainThreadMarker. Beide bestehenden Besitzer verwenden diese Werte. Eine während der Vorbereitung gewechselte Freigaberevision verwirft den Versuch über die vorhandenen Drop-/Retirement-Pfade. Ungültiges Profil oder fehlende Freigabe startet keinen Treiber und keine Codec-Fabrik. Bei späterem Konstruktionsfehler wird die bereits vorbereitete Source geschlossen; ihr Worker geht an seinen bestehenden Joiner. Verbrauchte Versuchsbudgets werden nicht zurückgesetzt.

Vorbereitung und progress starten keine Quelle. Erst start nimmt den unveränderten typisierten Input als Sink an. Der tatsächliche SDK-Start geschieht beim folgenden Source-progress auf main; die Codec-Fabrik läuft erst bei einem qualifizierten Bild auf dem Encoderthread. Eine angenommene Startanforderung ist keine SDK-/Codec-Bestätigung. Gesamt-Running verlangt Source-Running und tatsächlichen Codec-Ausgang. Ein zweiter Start desselben Versuchs wird abgewiesen.

## Gemeinsamer Stop und Fortschritt

Das klonbare reine Rust-Handle ist Send und Sync. Es kann Stop von einem anderen Thread anfordern und Zustände beobachten. Es schließt zuerst die eigene Input-/Publisher-Zulassung, dann Source-Control. Es verschiebt keinen SDK-Besitzer, startet keine Main-Aktion und führt keinen Join aus. Veraltete Handles greifen ausschließlich auf ihre konkreten Besitzer zu; sie rufen weder Screen.failed noch set_enabled auf und dürfen einen Ersatzpublisher derselben Freigaberevision nicht löschen.

Session-progress übergibt einen fertig erscheinenden Encoderhandle an seinen echten Joiner, überwacht Codec-/Source-Abschluss und die genaue Freigaberevision, bedient weiter den SDK-/Selection-Fortschritt auf main und übergibt den Sourcehandle an dessen eigenen Joiner. Ein asynchroner Codecfehler beendet dadurch auch eine statische Capture-Quelle ohne weiteren Bildcallback. Ein Sourcefehler schließt den Encoder noch im selben Fortschrittsschritt. Reine Handle-Abfragen ersetzen diesen tatsächlichen Main-Fortschritt nicht. Ein zukünftiger Aufrufer muss die private Main-Steuerung ausdrücklich bedienen; es ist noch kein Scheduler oder normaler UI-Pfad installiert.

Stop, Zustandsabfragen und SDK-Aufruf bilden keine globale atomare Operation mit einer konkurrierenden Freigabeänderung. Bereits zugelassene Operationen dürfen fertiglaufen; der nächste Fortschrittsschritt stoppt die alte Quelle. Kurze bestehende Datenmutex-Konkurrenz ist möglich. Es gibt keine harte Stop-Latenz, garantierte Hintergrundaufnahme oder Behauptung, dass ein ungeklärter SDK-Aufruf beendet wäre.

## Tatsächlicher Gesamtabschluss

Status enthält getrennte Source- und Encoderzustände, ersten beobachteten Stopgrund, Startfehler, Source-Verwerfungszähler und tatsächlichen Source-Worker-Join sowie die bestehenden Live-Stats. Die Beobachtungen sind kein atomarer Medienzustand. Stats belegen weder Peer-Quittungen noch vollständige Originale oder jeden Kernring-Pufferzugang.

Gesamt-Ended gibt es ausschließlich bei beiden Ended-Zuständen. Source-Ended verlangt bereits tatsächliche native SDK-/Selection-Feldfreigabe und wirklichen Source-Worker-Join. Encoder-Ended verlangt Codec-Zerstörung und wirklichen Encoder-Join. Native Done, Closing, ein Thread-is_finished, ein Zeitlimit oder nur einer der beiden Joins genügt nicht. Retained bleibt im Gesamtstatus sichtbar; SDK-Stop-/Start-Unklarheit oder blockierende Destruktoren bleiben offen.

Beide Fehlerergebnisse werden getrennt erhalten. Für den zusammengefassten Endfehler gilt deterministisch Source vor Encoder vor Startfehler; das behauptet keine zeitliche Reihenfolge zwischen unabhängigen Threads. Der erste beobachtete Stopgrund ersetzt keines der Fehlerergebnisse. Drop fordert gemeinsamen Stop an und lässt die tatsächlichen Besitzer/Handles durch ihre vorhandenen Main-Retirement-/Joiner-Pfade freigeben. Nach Drop bleibt das Handle zur Beobachtung verwendbar; es erzeugt keinen vorgetäuschten Abschluss.

## Prüfung und Grenzen

193 ausgewählte Rustfälle bestanden, ohne ignorierte Fälle: 128 Screen- und 65 Encoderfälle, davon 18 neue und alle 175 bisherigen. 747 Unitfälle inventarisiert; keine volle Suite. Die neuen Fälle verwenden den bestehenden synthetischen maingebundenen SDK-Treiber, dessen echte private Pool-/Clock-Fixture, echten Konverter, Source-/Encoderthreads und beide wirklichen Rust-Joiner. Die nicht sendbare Rc-Session wird auf ihrem tatsächlichen Encoderthread erzeugt, benutzt und zerstört. SPS kommt vom vorhandenen unabhängigen Bitschreiber; Access Units sind Struktur-Stubs und keine dekodierten Hardwarebilder.

Abgedeckt: kein impliziter Start, exakter Ursprung/Profil und rohe Capture-Fakten, Running erst nach beiden Besitzern, wiederholter/konkurrierender Stop, Stop vor SDK-Start, asynchrone Fabrik-/Encodefehler bei statischem Bild, Freigabewechsel/Pause/Resume, Stop während offener Startbestätigung, Done ohne Selection-Freigabe, blockierter Codec-Destruktor, ungeklärter SDK-Stop, beide unabhängigen Fehler, Drop während Encode, veraltetes Handle gegen Ersatzpublisher und begrenzte Vorbereitung mit Rückabwicklung.

Der Windows-Normalbuild wurde erfolgreich gebaut und nicht gestartet. Tatsächliche Ausgaben sowie jeder eingefrorene Versuch bleiben lokal erhalten. Maßgebliche Versuchshistorie und Diagnostik stehen im Buildbericht; frühere Fehlerstände bleiben erhalten. Änderungen betreffen vier frühere Modul-/Testbrückendeklarationen und drei neue Dateien; 833 frühere Eingaben und sämtliche früheren Implementierungs-/Testkörper bleiben erhalten. Insbesondere tatsächliche native API, Uhr, Farbe, SPS, Live-Kern, Source-/Encoderbesitzer, Abhängigkeiten und kompletter Cargo.lock bleiben unverändert. Android wurde nicht neu gebaut; früherer tatsächlicher ARM-Stand bleibt erhalten.

Mac-Rust-/SDK-/ABI-/Link, reales SCK-/VT-/SPS-/Dekodier-/Farb-/Transportverhalten, echte Ordner-/Pixel-Thermik und iOS-/Paritätsabnahme sind weiter offen. Der native Einstieg wurde auf ENVY nicht als Mac-Build geprüft. Normale UI und automatische Capture-Aktivierung bleiben aus. Gesamtauftrag Todo und noch nicht abnahmereif.

Nächste unabhängige Arbeit: private Hauptthread-Steuerung für vorhandenen Picker und Session. Explizite Benutzeranforderung, asynchrone Auswahl, Abbruch, Freigabewechsel und Ersatzversuch müssen den konkreten Besitzer halten und bis zur echten Freigabe weiterbedienen; alte Auswahl-/Fortschrittsereignisse dürfen keinen neuen Versuch beeinflussen. Bestehenden Picker/Stream/Codec wiederverwenden und normale UI erst nach notwendiger realer Mac-Abnahme aktivieren. Bei Antwort #264 zuerst sh scripts/native-macos-devices-check.sh auf dem bereitgestellten bestehenden Mac und reale Fehler bearbeiten; #261 bleibt ebenfalls offen.

Primärquellen: [Rust JoinHandle](https://doc.rust-lang.org/std/thread/struct.JoinHandle.html), [objc2 MainThreadMarker](https://docs.rs/objc2/latest/objc2/struct.MainThreadMarker.html). Lokale Belege: work/task155-macos-screen-session-verification.json, build-results.json, research.json und source-snapshot-*.json. Keine Anhänge.
