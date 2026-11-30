# Private macOS-Bildschirmfarbe für Livevideo

Formatgrenzen aktualisiert in TASK-0155 /375: SDR bis3840×2160, gleiche
Uhr-/Farb-/Freigabe- und Abschlussverträge. Die nachfolgenden früheren
Prüfberichte behalten ihre Herkunft; aktueller Build-/Testnachweis siehe
[Paritätsstand](native-parity.md). Geliehene SDK-Puffer sind einschließlich
Zeilenpadding auf35.389.440 Bytes begrenzt, eigene Kopien bleiben eng gepackt.


Stand: TASK-0155, Fortsetzung 222. Der private Stream hat jetzt einen begrenzten, synthetisch geprüften Übergang von beobachtetem sRGB/BGRA8 zu NV12 mit BT.709-Transfer, -Primärfarben, -Matrix und begrenztem Wertebereich. Der Übergang ist noch nicht an Source/Control, Encoder, Live-Publikation, Originalschreiber oder normale UI angeschlossen. Die tatsächlichen Apple-SDK-Pfade sind weiterhin ungeprüft.

## Gemeinsamer vorhandener Rechenkern

Die bisherige Windows-Umwandlung aus screen_frame.rs liegt jetzt in screen_frame/convert.rs. Windows und die private Mac-Schicht binden dieselbe Quelldatei ein. Die Abschlussprüfung vergleicht Schleife, Rundung und Transfer-LUT gegen den eingefrorenen Stand 221, abgesehen von Leerraum exakt gleich. Keine zweite Farbformel und keine neue Abhängigkeit. Der Windows-Wrapper behält Geometrie, Profil und Farbzulassung; die Alpha-Prüfung findet jetzt im gemeinsamen Kern nach seiner begrenzten Ausgabeallokation statt.

Der Kern dekodiert acht Bit sRGB in lineares RGB und kodiert mit dem bestehenden BT.709-Transfer neu. Er berechnet Luma und beide Farbdifferenzen, erhält alle Luma-Samples und filtert Chroma über ein zentriertes 2×2-Feld. Die vorhandene vorzeichenbehaftete Rundung bleibt erhalten. Das ist keine bloße Umbenennung der Farbmarkierung. Es gibt keine Größenänderung, Alphakomposition, HDR-Abbildung oder Annahme über nicht erfasste Originalqualität. Der unabhängige Gleitkomma-Vergleich prüft die getesteten Korpora mit höchstens einem Codewert Abweichung; er ist kein vollständiger mathematischer Fehlerbeweis und keine Messung der physischen Farbwiedergabe.

## Begrenzte, zusammengehörige Ausgabe

LiveConverter verlangt die exakte Capture-Plan-Geometrie und ganzzahlige Plan-Framerate in den vorhandenen Encoder-Settings. Gerade Maße ab 16×16 bis zur Capture-Grenze 3840×2160, ein bis 60 FPS und die bestehenden Bitratenregeln gelten gemeinsam. Abweichende Maße, Raten oder ein geänderter Plan werden nicht still korrigiert. Eine einzige wiederverwendete NV12-Allokation benötigt höchstens 12.441.600 Bytes; Reservierungsfehler werden zurückgegeben. Es gibt keinen weiteren RGB-Zwischenpuffer und keine neue Warteschlange. Die bestehenden drei BGRA-Leihen bleiben unverändert begrenzt.

Jedes Bild muss einen qualifizierten Stamp und die exakt passenden rohen PTS besitzen. Sequenz und beide lokalen Intervallgrenzen müssen nach der letzten Ausgabe steigen. Der erste erfolgreiche Frame bindet den Konverter an genau seinen Pool. Eine Weak-Referenz hält dessen Allokationsidentität gegen Wiederverwendung stabil, ohne Pool-Payloads nach dem letzten Besitzer zu behalten. Ein anderer Pool kann auch mit gleichem Plan und späteren PTS nicht übernommen werden. Preview-Lücken bleiben Lücken; der Adapter erzeugt weder Ersatzbilder noch Dauern.

Die Farbe muss am jeweiligen Bild tatsächlich als sRGB beobachtet sein. Unknown wird auch nach einem guten Bild abgewiesen. Jeder sichtbare Alphawert muss 255 sein; der Kern prüft alle Pixel vor dem ersten Ausgabeschreibzugriff. Der erste Fehler bleibt terminal. Alte Ausgabebytes sind danach kein erneut zurückgegebenes Ergebnis. Der besitzende BGRA-Frame bleibt unverändert.

Ein erfolgreiches LiveFrame leiht gleichzeitig den Quellframe und den Konverterpuffer. Rust verhindert damit Wiederverwendung des Puffers oder Freigabe des Quellrecords während dieser Leihe. Rohe Quellmetadaten einschließlich unbekannter Dauer, displayTime, Sequenz und Uhrintervall bleiben beim selben Ergebnis verfügbar. source_meta benennt weiterhin die sRGB-Quellfakten; color benennt die tatsächlich konvertierte BT.709/NV12-Ausgabe. Ein bereits ausgeliehener Quellframe darf auch nach Pool-Schließen noch konvertiert werden; erneute Aktualität oder eine laufende Quelle wird daraus nicht abgeleitet. Diese Zulassung gehört in die spätere Source-/Live-Schicht.

Die Ausgabe meldet ChromaLocation::Center. Die bestehende Mac-Encoderimplementierung bestätigt dafür noch keinen durchgehenden Screen-Vertrag. Vor der tatsächlichen Einspeisung müssen Bildpuffer-/Encoder-Signalisierung und ausgegebener H.264-Farbraum samt Chroma-Lage zusammenpassen. Ein Farbtag allein genügt dafür nicht. Diese Fortsetzung ergänzt keinen CoreVideo-/VideoToolbox-Aufruf und behauptet keinen echten Encodererfolg.

## Tatsächliche Prüfung

A1 wurde vor Cargo mit 824 ausgewählten Quellen eingefroren: vier frühere Quellen geändert, drei ergänzt, übrige 817 exakt erhalten. 131 Fälle bestanden, ein bestehender ausdrücklich geschützter Dateikorpus-Schreiber blieb ignoriert. Darin enthalten: 20 neue Farb-/Adapterfälle, alle 67 früheren privaten Screenfälle, fünf Windows-Screen-Regressionsfälle und 39 vom Namensfilter zusätzlich erfasste Android-Bildformatfälle. Die Android-Fälle laufen hier als gemeinsame Logik im Windows-Unitbinary. 667 Fälle wurden inventarisiert; keine vollständige Suite und kein neuer Android-Gerätenachweis.

Die neuen Fälle prüfen bekannte Primärfarben, Grau/Schwarz/Weiß und BGRA-Reihenfolge, alle 256 Graucodes, einen gemischten Korpus mit 65.536 Pixeln gegen unabhängige Gleitkommarechnung, zentriertes Chroma ohne Luma-Verlust, genaue Metadaten, Unknown-Farbe, alle 255 nicht deckenden Alphawerte, Fehler nach früherem Erfolg, unqualifizierte Zeit, Duplikate/Rücklauf, Quellen-/Planwechsel, Ausleihen über Stop, Preview-Lücken und denselben wiederverwendeten Ausgabespeicher. Ungültige Layouts einschließlich übergroßer Integer werden vor Schreibzugriff abgewiesen.

Alle drei Cargo-Befehle und der ganze Wrapper bestanden. Tatsächlich neu erzeugte Unit- und Windows-Normalbinärdatei nach Wrapper-Ende gesichert; normaler Client nicht gestartet. Warnungsüberschriften 12/12/3 unverändert; keine Compiler-, Test-, Hilfsskript- oder Patchfehler. Vier erfolglose rein lesende Pfadabfragen und eine über die offizielle Suche korrigierte Dokumentroute sind im Diagnoseaudit ausgewiesen. Native Besitzer, Uhrarithmetik, bisherige Testquellen, Web/Kern, Kamera/Audio, Codecs/Worker, Android-Quellen, ganzer Cargo.lock, Abhängigkeiten/Features und Apple-Mindestversion 12.0 erhalten. Frühere Quellen-, Fehler- und Binärstände bleiben erhalten.

Konkretes Mac-Rust, SDK-ABI, Link und echte Stream-/Farb-/Clock-/VideoToolbox-Aufrufe wurden auf ENVY nicht kompiliert oder ausgeführt. Das vorhandene Mac-Prüfskript erfasst die neuen synthetischen Fälle bereits über macos_screen::. Android wurde nicht neu gebaut oder installiert; sein früherer tatsächlicher ARM64-Stand bleibt erhalten. Keine reale Auswahl, Sensoren, Medien, Geräteinventur, Pakete, Signierung, Veröffentlichung oder Anhänge.

Nächster unabhängiger Schritt: private Source/Control mit demselben ausdrücklich übergebenen Ursprung, tatsächlichem Hauptthread-Fortschritt und bestätigtem Stop/Drain anbinden. Dabei Live-Frische, Fehler und verlustbehaftete Preview-Übergabe durchgängig behandeln; vor Codec-Einspeisung Center-Chroma-Signalisierung und tatsächlichen Ausgabevertrag bestätigen. Keine automatische Originalaufnahme daraus ableiten. Bei Antwort auf #264 zuerst sh scripts/native-macos-devices-check.sh auf dem bereitgestellten Mac, danach echte SDK-/Rust-/Linkfehler beheben. Fragen #261/#264 bleiben offen; Gesamtauftrag weiter Todo und nicht abnahmereif.

## Primärquellen und lokale Belege

- [Apple sRGB](https://developer.apple.com/documentation/coregraphics/cgcolorspace/srgb) und [W3C sRGB-Transfer](https://www.w3.org/TR/css-color-4/#predefined-sRGB)
- [ITU-R BT.709-6](https://www.itu.int/rec/R-REC-BT.709-6-201506-I/en), [Khronos Transfer-/Format-/Quantisierungsbeschreibung](https://registry.khronos.org/DataFormat/specs/1.4/dataformat.1.4.html)
- [Apple zentrierte Chroma-Lage](https://developer.apple.com/documentation/corevideo/kcvimagebufferchromalocation_center) und [progressiver Bildpufferschlüssel](https://developer.apple.com/documentation/corevideo/kcvimagebufferchromalocationtopfieldkey)

Lokale Belege: work/task155-macos-screen-color-verification.json, build-results.json, research.json und source-snapshot-a1.json.
