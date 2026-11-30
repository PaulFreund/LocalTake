# Android-Screen im Recorder: Besitz und Abschluss

Stand /388: Live-only benötigt weder Originalfreigabe noch Screen-Originalplatz. Andere Originalspuren warten nicht darauf. Der ursprüngliche Originalpfad mit tatsächlichem SDK-Drain und Codec-Join vor Prepared bleibt erhalten.

Stand 13.11.2026, TASK-0155 /388. Android-Screen-Live ist jetzt auch ohne Originalfreigabe möglich. Nach der ausdrücklichen OS-Auswahl registriert die normale Checkbox „Screen live im Raum erlauben“ vor dem Raumöffnen eine eigene Liveauswahl. Diese erzeugt weder Original-Consent noch Originalspur. Vor dem Raumöffnen kann derselbe SDK-Besitzer über die bisherigen SDR-/Zeitbestätigungen und die ausdrückliche Originalaktion zusätzlich für Originale freigegeben werden. Im bereits geöffneten Live-only-Raum wird kein neuer Originalplatz ergänzt.

Beide Rollen behalten die genaue Lease, Revision, Raumzeit und gemeinsame SDK-/Main-/Java-Abschlussautorität. Die normale UI wartet vor Übergabe auf tatsächlichen Vorschau-Drain. Neue Auswahl wird erst nach nativen Joins und Java-Dienstabschluss angeboten; Liveerlaubnis wird nicht übernommen. Ein reservierter Originalersatz wartet weiterhin auf seine neue ausdrückliche Originalfreigabe und wird nicht vorzeitig als Live-only konstruiert. Lifecycle-Unterbrechung widerruft auch einen bereits von Main an Channel oder Konstruktionsauftrag übergebenen Live-only-Besitzer.

Der Recorder wartet bei Live-only nicht auf eine Original-Screenquelle. Ein eigenständiger synthetischer Audiotake durchläuft den wirklichen Recorder, Store und das hashgeprüfte Archiv vollständig, während der Live-Screen-Verbraucher aktiv bleibt und keine Screen-Originalspur erzeugt wird. Der bisherige Originalpfad einschließlich geplanter Zeiten, Qualität, Farb-/SEI-Verträgen und Leerlaufübergabe bleibt erhalten. Live-only verwendet denselben qualifizierten Latest-Verbraucher und den begrenzten Encoder; ein weiterer Projektionsbesitzer wird nicht geöffnet. Fehler bleiben bis zur ausdrücklichen neuen Liveaktivierung gesperrt. Bilder vor deren Zeitgrenze dürfen nicht publizieren.

272 verschiedene gezielte Tests bestehen, zehn davon neu; 18 bisherige Fälle bleiben ignoriert. Inventar 1393 mit allen 1383 bisherigen Namen. Beide genauen Vorprüfungen und alle zehn abschließenden Gruppen haben Exit 0; 298 Beobachtungen enthalten doppelt gefilterte Android-UI-Fälle. 376 alte Testdateien geprüft: 374 vollständig unverändert, zwei nur um Modulimporte ergänzt; alte Testkörper, Fristen und Ignore-Regeln unverändert. Die Fehlerläufe des neuen Retrytests bleiben dokumentiert: erst Lock-Panic beim Diagnostik-Warten, dann eine unnötige zweite SDK-Startannahme und ein vor dem neuen Epoch liegendes festes Testbild. Der korrigierte Fall liefert frische Fakten auf derselben synthetischen Quelluhr und verlangt tatsächlichen Neuversuch und Publikation, ohne Zeitgrenzen zu lockern. Ein bestehender Mischquellenfall verpasste einmal sein Kamerastartfenster; derselbe Fall und anschließend die ganze betroffene Gruppe bestanden mit unveränderter Binärdatei. Die anfänglichen Protokolle bleiben erhalten.

Normale Builds aus A4 und unabhängige Paket-/JNI-/Einstiegsprüfungen bestehen: Windows x64 (5 Cargo-Warnungen), unsigniertes Android ARM64 (19 Rust-/ 3 Java-Optionswarnungen), 629 native Eingaben. SDK, Activity, Uhr und Codec sind in den Tests synthetisch; tatsächliche Worker-, Join-, UI-, Recorder-/Store-/Archivabläufe laufen. Keine reale Projektion oder Hardwarecodec-Sitzung. Apple-Pakete behalten ältere Quellenstände.

Gesamtauftrag weiter Todo. Vollständige native Medien-/Web-Mischsitzungsparität, praktische Geräte-/UHD-/Dauerlast- sowie Release-/Archivabnahme bleiben offen. Beim Originalpfad pausiert Live weiterhin von Prepare bis zum geplanten Start; nach Stop ist eine frische OS-Auswahl erforderlich. Gestrichene Web-Handy-/Wärmetests bleiben gestrichen. Fortsetzung und Nachweise: work/task155-turn388-checkpoint.json; 1111 Quellenpins. .env, Cargo.lock und bisherige Artefakte erhalten. Keine App-/Sensor-/Dialogstarts, Installation, Signierung, Veröffentlichung oder Anhänge.

## Historischer Stand 382

TASK-0155 /382, 13.11.2026. Der private Channel verbindet den vorhandenen Android-Projektionsbesitzer mit dem normalen Recorder und seinen Take-/Video-/Store-Workern. Die sichtbare Android-Oberfläche bietet weiterhin lokale Vorschau. Die endgültige UI-/Live- und Lifecycle-Anbindung bleibt offen.

## Einmalige Bindung

room::Channel::spawn übernimmt einen vorhandenen Owner und die ausdrückliche Freigabe für Originalaufnahme, gelieferten SDR-Puffer und Bildpuffer-Fertigstellungszeit. Es öffnet keine zweite Projektion. Der frühere Vorschauverbraucher muss zuvor tatsächlich zurückgegeben worden sein. Konstruktion und abschließendes Verwerfen gehören in den verwalteten Quellenablauf; Drop kann auf den echten Join warten und ist kein Ersatz für einen wartenden UI-Schließauftrag.

Raumursprung, unveränderte Geometrie, Qualitätsprofil und Freigaberevision sind fest. open prüft den PreparedTake und den passenden Writer, bevor es die einmalige Bindung verbraucht. Der SDK-Worker bleibt Eigentümer aller SDK-Objekte. Ein zusätzlicher Produzent bewegt nur Rust-Daten und bedient die vorhandene einzelne Rohbildübergabe sowie begrenzte NV12-Holds. Ohne Bindung oder Startauftrag wartet er auf seiner Condvar; die inaktive SDK-Gesundheitsprüfung bleibt begrenzt.

Prepared bestätigt die reservierte geordnete Consumer-Lease. Running bezeichnet den angenommenen Startauftrag; die SDK-Aufnahme beginnt über Originals::next frühestens am geplanten Instant. Gleichlautende Start-/Stopwiederholungen sind idempotent; fremde Takes, Ursprünge, Profile oder Stopidentitäten werden abgewiesen. Ein geöffneter oder beendeter Channel wird nicht automatisch für den nächsten Take freigegeben. Dieser benötigt eine neue ausdrückliche Channel-Freigabe.

## Abschlussbarrieren

Der Produzent verarbeitet den authentischen Stop mit den bestehenden 100 ms Vorlauf und höchstens 500 ms pro Präsentationsintervall. Er erfindet keine Aufnahmezeit bei stehender Quelle. Das binäre 166-Byte-SEI und die getrennten Rohzeit-/Präsentationsfakten bleiben wie in [Android-Screen-Originale](android-screen-originals.md) beschrieben.

1. Alle Quellen erhalten zuerst ihren Stop- oder Abbruchauftrag.
2. Der Screen-Produzent schließt seine Consumer-Lease und wartet auf die tatsächliche native Pause/Drain- oder Owner-Endbestätigung.
3. Er joint den bisherigen SDK-Worker. Erst bei fehlerfreier Bestätigung geht der exakte Stop an den Writer.
4. Der Recorder wartet auf den tatsächlichen Join des Produzenten. State::Ended allein ist dafür kein Ersatz; Channel::completion enthält erst nach dem Join dessen Nachweis.
5. Anschließend schließen die vorhandenen Video-/Store-Worker und der Take finalisiert das Archiv.

Source::close und Channel::close_room halten genau einen asynchronen Joinauftrag. Der gespeicherte JoinHandle wird per mutabler Referenz abgewartet; nach Abbruch eines Warteaufrufs bleibt er im Besitzer für den nächsten Aufruf. Ein Zeitlimit bestätigt keinen Ressourcenabschluss. Diese Wahl entspricht der dokumentierten [Tokio-Cancel-Sicherheit](https://docs.rs/tokio/1.54.1/tokio/task/struct.JoinHandle.html#cancel-safety); die zusätzliche native Besitz- und Ergebnisbestätigung prüft dieser Pfad selbst.

Auch eine ungebundene Quelle bleibt bis zum SDK- und Produzenten-Join gehalten. Beim Verwerfen einer Quellplanung wird der neueste Watch-Wert zusätzlich zur übernommenen Planung geschlossen. Der geliehene Watch-Leseschutz ist zuvor abgegeben; alle Schließsignale werden vor dem ersten Join ausgegeben. Fehlgeschlagene native Pause, Uhrverlust, Producer-/SDK-Fehler, Überlastung oder ein zu später Stop ergeben einen Teilbestand, wenn bereits Daten dauerhaft vorliegen.

## Prüfgrenze

Die sieben neuen Fälle verwenden den bisherigen !Send-Fake-SDK und eine synthetische Uhr/AVC-Grenze. Recorder, Produzent, tatsächliche Threads und Joins, Video-/Store-Worker, Archivprüfung und erneutes Öffnen sind echt. Die Mischaufnahme enthält die vollständigen 27 synthetischen Kamerabilder für den unveränderten 900-ms-Zeitraum und getrennte gemessene/gehaltene Screenintervalle. Zwei gehaltene SDK-Destruktoren prüfen den Abbruch eines noch nicht übernommenen Quellenwechsels; zehn abgebrochene Warteaufrufe erzeugen genau einen Joinauftrag.

Synthetisches AVC bestätigt keine abspielbaren Bilder, reale Android-Projektion, Hardwarecodec-Kompatibilität oder Geräte-/UHD-/Dauerlast. Die normalen Build-/Paketnachweise und ursprünglichen Fehler stehen in work/task155-turn382-checkpoint.json. Die normale UI muss noch Freigaben, Vorgängerabschluss, Raumzuordnung und Lifecycle bis zu diesen Abschlussbarrieren anbinden; eine lokale Vorschaufreigabe gewährt keine Original- oder Liveübertragung.
