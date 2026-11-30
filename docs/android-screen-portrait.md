# Android-Bildschirmvorschau im Hochformat

TASK-0155, turn 210. Die vorhandene ausdrückliche [Bildschirmauswahl und lokale Vorschau](android-screen-preview.md) akzeptiert jetzt auch hohe Hochformatquellen, etwa 1080×2400, 1440×3120 oder 2160×3840. Java-Freigabe, Rust-Bildimport und Thumbnail prüfen denselben rechteckigen Geometriebereich. Die sichtbaren Maße bleiben gerade und mindestens 16×16; die längere Seite darf höchstens 3840, die kürzere höchstens 2160 Pixel haben. Quelle und Quellzeit werden weder gedreht, verkleinert noch ersetzt. Die kleinen UI-Thumbnails bleiben reine Darstellung.

| Grenze                                    | Unveränderter Höchstwert |
| ----------------------------------------- | -----------------------: |
| Sichtbare Pixel je Quellbild              |                  8294400 |
| Eigene BGRA-Ausgabe je Quellbild          |           33177600 Bytes |
| Eingangs-Zeilenabstand                    |              16384 Bytes |
| Eingangsplane / JNI-Direktpufferkapazität |  37748736 Bytes (36 MiB) |
| RGB-Thumbnail                             |            320×180 Pixel |

Alle Pufferbedingungen müssen zugleich erfüllt sein. Eine zulässige Hochformatgeometrie erlaubt keinen beliebig gepolsterten Puffer: beispielsweise überschreitet 2160×3840 mit 16384 Bytes Zeilenabstand die Plane-Grenze und wird abgewiesen. Der Storage-Ausschnitt darf wie bisher ungerade, abgeschnittene Randpixel enthalten, muss aber ebenfalls in den rechteckigen Bereich passen. Ein 3840×3840-Puffer oder 2162×2162-Quadrat wird abgewiesen. Die Werte begrenzen einzelne eigene Bildpuffer; SDK-/GPU-Speicher, mehrere schon an Aufrufer übergebene Bilder und die gesamte App liegen außerhalb dieser Aussage.

Die ausgewählte Geometrie bleibt fest. Drehen oder Größenwechsel beendet die alte Quelle; eine spätere Rückkehr zu alten Maßen belebt sie nicht wieder. Der Bild-Fehlerpfad versucht die ausgeliehene Image-Freigabe weiterhin genau einmal. Projektionsbesitzer, Activity-/Dienstlebensdauer, Thread-Joins, Pausen, 200-ms-Vorschauabstand und die genaue JNI-Leihe sind unverändert. Originalprofil und Encodergrenzen bleiben getrennt; die Erweiterung schaltet Bildschirmoriginale oder Liveversand nicht frei.

39 ausgewählte Rustfälle bestanden, darunter vier neue: vollständige Hochformatkopien mit Randpixeln und rohen Nanosekunden, Hochformat-Plane-/Ausgabebudgets, Drehungsfehler mit einmaliger Freigabe und Schutz der bisherigen Windows-Original-/Codecgrenzen. Vorhandene Thumbnailtests prüfen nun auch die hohen Formate. 32 Produktions-Java-Zustandsgruppen und eine SDK-Konstantengruppe bestanden; zwei Zustandsgruppen sind neu. Diese Prüfungen verwenden synthetische Bilder und die wirklichen reinen Zustandsklassen, führen aber keine Android-API aus. Die native Unitdatei enthält 467 Fälle; ausgeführt wurde der betroffene 39-Fälle-Filter.

Der eingefrorene A1-Stand bestand den vollständigen Wrapper mit drei Cargo-Befehlen: betroffene Rusttests, normaler Windows-Client und ARM64-Bibliothek. 22 Javaquellen wurden gegen das vorhandene SDK 36 kompiliert, 44 Klassen erhalten, bestehende JNI-Verträge und ELF geprüft. Die Ergebnisse und vollständigen Warnungen liegen lokal unter work/task155-android-screen-portrait-*. Der letzte 209-Nachweis für unveränderte JNI-/Lifecycle-/Session-Abschlusspfade bleibt erhalten; diese Filter wurden ohne neue Änderung nicht wiederholt.

Keine App, Berechtigungsanfrage, MediaProjection, Kamera, Mikrofon oder Displayquelle wurde gestartet. Keine Paketierung, Installation, Signierung oder Anhänge. Der Null-Surface-Bootstrap und echte Android-Callbackfolgen bleiben Geräteprüfungen. Produziertes sRGB belegt keine unveränderte HDR-Quelle; rohe Image-Nanosekunden sind weiterhin keine bestätigte Raum-/QPC-/RTP-Zeit. Reale Ordner-/Pixel-/Apple-Nachweise bleiben in Fragen 261/264 offen. Der Gesamtauftrag ist noch nicht zur Abnahme bereit.
