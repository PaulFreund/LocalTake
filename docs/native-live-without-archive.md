# Native Live-Medien ohne Originalablage

TASK-0155, 06.11.2026. Fortsetzung der in
[android-live-ready.md](android-live-ready.md) nachgewiesenen fehlenden Betriebsart.

Die raumeigene Mediensteuerung entsteht jetzt unabhängig von der Ordnerwahl.
`recording::Scope` trägt ein optionales geöffnetes Archiv; die Factory wird
auch bei `None` aufgerufen. Live-Audio und Live-Kamera/Vorschau behalten ihre
eigenen Freigaben. Es gibt keine versteckte Ersatzablage. Originalvorbereitung
verlangt weiterhin ein verfügbares Archiv: Der Kern sendet eine negative
Bereitschaft, der Adapter weist auch einen unerwarteten direkten Auftrag ab,
ohne den Live-Eingang zu schließen. Ein Originalwriter erhält ausschließlich
ein tatsächlich vorhandenes Archiv.

Raum-/Profilleases bleiben unabhängig von der Archivoption bis zum wirklichen
Adapterende gebunden. Bei vorhandenem Archiv hält der Wrapper auch dessen
Besitz weiterhin über alle tatsächlichen Quellen-/Workerjoins. Keine Änderung
an Capture, Codec, Qualität, Samplezeit, Queue-, XRun- oder Originalgrenzen.

334 Kernprüfungen und 167 Clientprüfungen einschließlich der ausdrücklich
aktivierten endlichen Sample-/Paketvergleichsprobe bestanden. Neu geprüft:
Originalvorbereitung ohne Archiv wird abgelehnt, der Medienport bleibt offen;
abgebrochener Close hält Profil-/Raumleases mit und ohne Archiv; der echte
Raumactor erzeugt die Livesteuerung ohne Archiv, öffnet vor Freigabe keine
Quelle, wartet beim Quellenwechsel auf den gehaltenen Vorgänger und hält beim
Trennen die Identitätssperre bis zum tatsächlichen Quellenende. Vorhandene
Archiv-/Finalisierungsfälle bleiben in der Kernsuite abgedeckt. Ein erster
Client-Testaufbau benutzte private Kernmethoden; durch synthetische Fixturedatei
und OS-Dateilockprüfung korrigiert. Fehlversuch und Eingabekandidat erhalten.
Formatcheck und Androidbuild bestanden.

APK `752fb507` mit bestehendem Debugschlüssel signiert, unabhängig auf ZIP-CRC,
ARM64, 16-KiB-Ausrichtung, Activity und Bibliotheken geprüft und regulär
aktualisiert. 631 Compilerbelege: Client/Kern/übrige Pakete opt0, SHA2 opt3,
Debug-/Overflowprüfungen aktiv, Original-Profiler aus. Fünf andere Paketnutzdaten
einschließlich Dex bytegleich zum vorherigen APK.

Laufzeit: eigener API-36-AVD, ARM64 über Nativebridge auf x86_64, zwei CPUs/
2 GiB, Hostaudio/Kameras aus; neuer privater Loopbackraum und lokaler Vue-/
Edge-Empfänger ohne eigene Quellen oder externe ICE-Dienste. Mikrofonrecht,
interner SDK-Eingang und Livefreigabe ausdrücklich erteilt. Angeforderte und
aktive Route 8 bestätigt. Ordnerwahl vor Beitritt, in den Pausen, vor Trennen
und nach Bereinigung null. Kein Writer/Take, kein neuer Diagnosearchivordner.
Originalvorbereitung im verbundenen Raum deaktiviert.

Der erste Kaltstart schließt nach 504 ms Capture wegen unterbrochener
Geräte-/Samplezeit am dritten Block, Position 2048; kein RTP-Paket veröffentlicht.
Die 30-s-Sammlung erreicht ihr Minimum 50 nicht. Der vorhandene Schutz bleibt
erhalten; der Fehler wird angezeigt, keine automatische Wiederholung. Zwei
ausdrückliche Fortsetzungen laufen anschließend 29,895 und 24,202 s bis zur
manuellen Pause. Alle sechs Probe-/Eingangsstreams auf ihrem Besitzerthread
geschlossen, die drei gestarteten vorher gestoppt.

Die beiden Ausschnitte enthalten 304/305 dekodierte Pakete, zusammen 609/
584.640 endliche Mono-/48-kHz-Samples. Keine Verlustfreiheit: Fortsetzung 1 hat
14 Capture-Überläufe, 22.528 fehlende Eingangsframes und zehn Subscriber-
Übersprünge. Ihr Ausschnitt hat zehn fehlende ganze 20-ms-Positionen und einen
weiteren RTP-Abstand von 23.552 Samples. Fortsetzung 2 hat keine neuen Capture-
Lücken, aber zwei Opus-Busy-Ereignisse und zwei fehlende 20-ms-Positionen im
Ausschnitt. Gemeldeter Netzverlust null schließt Verluste vor dem Netz nicht
aus. Keine Rohmedien gespeichert. Beide Pausen: 34,488/33,637 s unveränderte
Netzpaket-/Bytezähler; PLC kann währenddessen die Samplezähler erhöhen.

Normal trennen entfernt den Peer. Alle 14 alten Raumdateien und 671
Archivdateien bytegleich, neuer Zugang erhalten: 15 Räume. Quellen-/Livewahl,
Mikrofonrecht/Testflags, IMEs und Weiterleitung bereinigt; Produkt, Web,
Koordinator, Emulator und ADB beendet, abschließende Prozess-/Portprüfung leer.
Keine Quell-/Aufnahme-/Belegdatei gelöscht, verschoben oder komprimiert.

Belege: `work/task155-android-live-no-archive-verification.json` und
`work/task155-android-live-no-archive-next-work.json`. 511 Produkteingaben,
Hash `baf37edbad0b5cf2c412e4b186c40bfe800239a20819cd8e051ebb876557816a`.
Kein neuer normaler Windowsfenster-, physischer, OEM-, API26–35- oder
Apple-Nachweis; keine frischen Server-/Web-Suiten. Keine allgemeine Kaltstart-,
Leistungs- oder Originalqueue-Behebung behauptet. Gesamtticket bleibt Todo.
