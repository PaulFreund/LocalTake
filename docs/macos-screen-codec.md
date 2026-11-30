# Privater macOS-Screen-Codec

Formatgrenzen aktualisiert in TASK-0155 /375: SDR bis3840×2160, gleiche
Uhr-/Farb-/Freigabe- und Abschlussverträge. Die nachfolgenden früheren
Prüfberichte behalten ihre Herkunft; aktueller Build-/Testnachweis siehe
[Paritätsstand](native-parity.md). Geliehene SDK-Puffer sind einschließlich
Zeilenpadding auf35.389.440 Bytes begrenzt, eigene Kopien bleiben eng gepackt.


Stand: TASK-0155, Fortsetzung 224. Die bestehende [Screen-Konvertierung](macos-screen-color.md) besitzt eine eigene typisierte Grenze zum vorhandenen Mac-Encoder. Sie ist noch nicht mit der [Source](macos-screen-source.md), Raum-Publikation, Originalaufnahme oder normalen UI verbunden. Apple-Rust/SDK und reale VideoToolbox-Ausgabe bleiben auf ENVY ungeprüft.

## Annahme und Besitz

Screen<S> nimmt als einzigen Bildeingang ein geliehenes LiveFrame des vorhandenen Konverters an. Breite/Höhe, Bildrate und Bitrate müssen vollständig mit den vorbereiteten Settings übereinstimmen; NV12-Farbe muss narrow-range BT.709 und Chroma zentriert sein. Nach einem Fehler bleiben weitere Bilder gesperrt. Vor dem Probe-Encode und nach Abschluss werden keine Bilder angenommen. Die Geometrie bleibt bei höchstens 3840×2160 und ganzzahlig 1–60 FPS; die vorhandene Settings-Prüfung verlangt gerade Maße und mindestens 16×16.

Es gibt keinen neuen unqualifizierten Byte-Einstieg für Screen und keinen ungeprüften Produktionskonstruktor für LiveFrame. Ein kleiner, ausschließlich unter cfg(test) übersetzter Helfer leiht den Tests ein tatsächlich konvertiertes synthetisches Bild aus dem vorhandenen privaten Pool. Die bisherigen Testquellen und die Produktions-Konvertierung bleiben unverändert.

Native::create_screen ist ein ausdrücklicher privater Einstieg. Der vorhandene VideoToolbox-Besitzer bleibt nicht sendbar und gehört auf seinen Encoderthread. Hardware-Anforderung, NV12 video range, begrenzter Pixelpool, eine abgeschlossene Eingabe vor der nächsten und Fehlerbehandlung werden weiterverwendet. Ein gespeichertes Screen-Merkmal wird bei der Neuerzeugung nach der verworfenen Probe beibehalten. Die normalen Fabriken bleiben unverändert.

## Puffer und tatsächliches SPS

Für progressive Bilder wird vor jeder Screen-Eingabe der dokumentierte Chroma-Schlüssel des oberen Felds auf Center gesetzt. Die drei vorhandenen BT.709-Attachments und Center werden am selben besessenen Pixelpuffer mit CVBufferCopyAttachment zurückgelesen. Jeder zurückgegebene +1-CF-Wert wird sofort unter bestehendem RAII übernommen; ShouldPropagate und CFEqual müssen stimmen. Fehlende oder widersprüchliche Werte führen zum Fehler. Das ersetzt keinen Nachweis dessen, was der Hardware-Encoder tatsächlich erzeugt.

Deshalb wird das rohe SPS der verworfenen Probe und jeder späteren Ausgabe zusätzlich geprüft: Baseline, progressive 4:2:0, exakte zugeschnittene Maße, ausdrücklich narrow range und Primaries/Transfer/Matrix jeweils BT.709, ausdrücklich beide Chroma-Orte Typ 1. Fehlende VUI-, Farb- oder Chroma-Felder gelten nicht als Bestätigung. Vorhandene Timing-Angaben benötigen eine von null verschiedene Zeitbasis und dürfen hier keine feste Bildrate behaupten. Der begrenzte Parser konsumiert außerdem HRD- und Restriktions-Syntax, begrenzt deren Zähler und lehnt nicht erwartete Restbits ab.

Die neue Mac-Prüfung schreibt kein SPS um und ersetzt keine fehlenden Angaben durch Annahmen. Der vorhandene Vergleich mit dem exakten rohen SPS/PPS der Probe bleibt bestehen; auch ein ansonsten gültiger späterer Konfigurationswechsel verlangt einen neuen Encoder-/Spurepoch. Für Windows wird derselbe Parser mit dem bisherigen Signalisierungsmodus verwendet; dessen bestehende und neue Regressionstests bestehen. Es gibt keine allgemeine H.264-Konformitätsprüfung oder Bestätigung aller VUI-Bedeutungen.

Die offizielle Beschreibung von [progressiver Chroma-Position](https://developer.apple.com/documentation/corevideo/image-buffer-chroma-location-constants) und [CopyAttachment](<https://developer.apple.com/documentation/corevideo/cvbuffercopyattachment(_:_:_:)>) wurde geprüft. CopyAttachment beginnt bei macOS 12.0, passend zur unveränderten Mindestversion. Die vorhandene private Picker-Funktion verlangt weiterhin macOS 14. [H.264 Annex E](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-H.264-202408-I%21%21PDF-E&lang=e&type=items) und [H.274 Tabelle 3](https://www.itu.int/epublications/publication/itu-t-h-274-v3-2023-09-versatile-supplemental-enhancement-information-messages-for-coded-video-bitstreams) beschreiben die expliziten Chroma-Orte; Typ 1 entspricht dem verwendeten zentrierten Raster.

## Zeit und verbleibende Integration

Der Aufrufer übergibt die ausdrücklich gewählte Live-Präsentationszeit und Dauer. Die vorhandene Timeline prüft sie exakt und zusammenhängend. Rohe Capture-PTS, auch ungültige rohe Dauer, displayTime, Sequenz und Uhrintervall bleiben am Frame unverändert. Die neue Grenze erfindet keine Dauer, Ersatzbilder oder Originalzeit und führt selbst keine Frischeprüfung aus. Dafür bleibt die Source-Zulassung zuständig. Screen-Lücken und verlustbehaftete Kopien werden dadurch nicht zu einer vollständigen Originalspur.

Als Nächstes ist der private Live-Encoderbesitzer anzubinden: vollständige NV12-/Farb-/Chroma-Qualifikation und eine ausdrücklich festgelegte Live-Zeit-/Lückenregel durch einen begrenzten Übergang erhalten. Native darf dabei nicht in den geteilten Source-Sink verschoben werden; Erzeugung, Probe, Reset, Encode, Finish und Zerstörung gehören auf denselben Besitzerthread. Die Kamera-Views verlieren Chroma-Information und werden nicht still als Übergang verwendet. Anschließend folgen Source-/Main-Fortschritts- und UI-Anbindung. Keine Wiederholung von Picker, Stream, Uhr, Farbe oder diesem Codecvertrag.

## Tatsächliche Prüfung

A2: 152 ausgewählte Fälle bestanden, keine ignoriert: 110 bisherige Screen- und 42 Encoderfälle, davon 16 neu und 26 bisherig. 706 Unitfälle wurden inventarisiert; keine volle Suite. Die neuen Fälle verwenden den realen Konverter und eine synthetische Session mit einem unabhängigen SPS-Bitschreiber. Sie prüfen unveränderte Bytes/Metadaten, exakte Live-Zeiten, Probe und jede Ausgabe, Konfigurationswechsel, Settings/Zeiten, terminale Sink-/Drainfehler, fehlende oder widersprüchliche Farbe/Chroma, feste/ungültige Zeitbasis, beschädigte SPS/Restbits, Geometrie/Profil/Progressivität sowie begrenzte HRD-/Restriktionszähler. Die synthetischen Access Units sind Struktur-Stubs und kein dekodierbarer Hardware-Ausgang.

A1 scheiterte beim Kompilieren an der Untermodulauflösung unter dem bestehenden expliziten Mac-Modulpfad. Vor Korrekturen wurden das Ende des ganzen Wrappers, eingefrorene Quellen und Logs gesichert. Es entstand kein natives Binary; Encodergruppe und Normalbuild wurden nicht erreicht. A2 ergänzt nur die zwei expliziten Modulpfade und besteht beide Testgruppen und den Windows-Normalbuild. Vier Cargo-Befehle insgesamt: drei erfolgreich, ein Compilerfehler; keine fehlgeschlagenen Laufzeittests oder Hilfsskripte. Ein lesender Zugriff auf einen geratenen Rehash-Helfernamen scheiterte; rg fand den richtigen Pfad. Finale Warnungsüberschriften 12/12/3 unverändert.

831 Quellen wurden vor jedem Versuch eingefroren: sieben frühere Dateien geändert, drei ergänzt, übrige 821 exakt erhalten. Vorherige erfolgreiche und fehlgeschlagene Quellen/Logs/Binaries, ganzer Cargo.lock, .env und Schlüssel bleiben erhalten. Keine neuen Abhängigkeiten oder Features. Der Normalclient wurde nicht gestartet. Android wurde nicht neu gebaut; der frühere tatsächliche ARM-Stand bleibt erhalten.

Ein realer VT-Encoder könnte erforderliche SPS-Felder weglassen und wird dann von dieser strengen Grenze abgewiesen. Die lokale Attachment-Rücklesung beweist weder dessen Bitstrom noch dekodierte Farbe/Chroma. Bei Antwort auf #264 zuerst das vorhandene Mac-SDK-/Rust-/Link-Prüfskript auf dem bereitgestellten Mac ausführen, anschließend den realen synthetischen Encoder-/SPS-/Dekodiernachweis; erst anhand dieses Ergebnisses eine konkrete Anpassung wählen. Fragen #261/#264 bleiben offen. Echter Ordner-/Pixel-/Thermiknachweis, weitere native/iOS-Parität und gemischte Sitzungen fehlen weiterhin. Gesamtauftrag Todo, nicht abnahmereif. Keine realen Quellen, Auswahl, Inventur, SDK-/Geräteaktualisierung, Pakete oder Anhänge.

Lokale Belege: work/task155-macos-screen-codec-verification.json, build-results.json, research.json sowie source-snapshot-a1/a2.json.
