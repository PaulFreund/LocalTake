# Android-Liveaudio mit einem lokalen Webempfänger

Am 06.11.2026 wurde die tatsächliche Android-App im eigenen API-36-AVD mit
dem aktuellen Vue-Webclient verbunden. Verwendet wurde das bereits geprüfte
APK `ffd4b4c2`, ohne neuen Produktbuild oder Quellenänderung. Der AVD lief
mit zwei CPUs, 2 GiB RAM, ARM64-Nativebridge und SwiftShader. Hostaudio und
Kameras waren ausgeschaltet. Die virtuelle Audioquelle ist kein physischer
Mikrofon-, Klangqualitäts-, Laufzeit- oder Thermiknachweis.

## Freigaben und tatsächlicher Versand

Ein frischer privater Loopbackraum, ein neuer Koordinator mit ausschließlich
flüchtigem Signierschlüssel und ein eigenes wegwerfbares Edge-Profil wurden
verwendet. Keine externen STUN-/TURN-Dienste. Alte gespeicherte Räume wurden
nicht unter einem neuen Schlüssel geöffnet. Web blieb ohne Quellen,
Liveausgabe war dort pausiert. Android verwendete den vorhandenen eigenen
synthetischen Archivordner als Voraussetzung seines Medienadapters; kein
Take wurde vorbereitet oder gestartet, kein Originalwriter angelegt.

Android-Berechtigung, einzelne Quellenfreigabe und Livefreigabe wurden
getrennt bedient. Mit OS-Freigabe und Quelle, aber ohne Livefreigabe, waren
RTC-Verbindung und beide Datenkanäle offen; kein AAudio-Eingang wurde
geöffnet und kein Audio empfangen. Nach Trennen, ausdrücklicher Livefreigabe
und Öffnen desselben frischen Raums empfing Web tatsächlich Opus-Audio.

Die sichtbaren Nummern gelten nur für diese Geräteabfrage. Das interne
Mikrofon war Eintrag 2, angeforderte und vom SDK bestätigte Route 8.
Ausgehandelt wurden 48 kHz / zwei Floatkanäle. Der vorhandene Liveadapter
bildet daraus sein begrenztes Mono-/48-kHz-/Opus-Profil. Der Web-Prüfer
dekodierte mit expliziter Mono-Konfiguration 960 Samples je 20-ms-Paket.
Das SDP-Opus-Profil meldet zwei unterstützte Kanäle; dies ist keine Aussage
über zwei unabhängig gesendete Mikrofonspuren.

## Pause, Ersatz und Fehler

Pause stoppte und schloss den laufenden Eingang auf demselben Besitzerthread.
Nach dem Auslaufen blieben die Web-Netzzähler in zwei Messungen über drei
Sekunden bei 6.170 Paketen / 747.529 Byte. Webs PLC-/Jitterpuffer-Samplezähler
liefen dabei weiter; diese Ersatzsamples sind keine neu empfangenen Pakete.
Ausdrückliches Fortsetzen öffnete einen neuen Eingang derselben Route.

Der Ersatzkandidat „4 · Telefonie“ änderte den laufenden Eingang zunächst
nicht. Erst die Bestätigung schloss die bisherige Route und versuchte Route
10. Der AVD lehnte sie mit `AAUDIO_ERROR_INTERNAL (-896)` ab, AudioFlinger
meldete `-1`. Die App zeigte den Fehler; während der anschließenden
Beobachtung gab es keinen neuen Öffnungsversuch oder Gerätefallback. Die
Audio-Sammlung erreichte deshalb ihre geforderte Paketanzahl nicht. Aus der
Geräteauflistung folgt keine allgemeine Öffnungsfähigkeit dieser Route.

Danach wurde ausdrücklich „1 · FM-Tuner“ bestätigt. Angeforderte und aktive
Route 12 stimmten überein; wieder 48 kHz / zwei Floatkanäle, tatsächlicher
Opus-Empfang im bestehenden RTC-Link. Remote-Mix wurde nicht aufgenommen;
ein so benannter Navigations-Screenshot zeigt nur die geöffnete Auswahl.

„Trennen“ bei laufendem FM-Tuner stoppte und schloss auch den letzten Eingang;
Web entfernte den Peer. Insgesamt sieben Öffnungsversuche: drei vorbereitende
Formatabfragen, drei gestartete Eingänge und die abgelehnte Telefonieroute.
Alle sechs erfolgreich geöffneten Streams wurden auf ihrem jeweiligen
Besitzerthread geschlossen. Die drei gestarteten Streams wurden vorher
gestoppt; kein Überlappen beim Ersatz nachgewiesen.

## Empfängerprüfung und Grenzen

| Ausschnitt | Empfangene/dekodierte Pakete | Dekodierte Samples | RTP-Beobachtung |
| --- | ---: | ---: | --- |
| Erstes Live-Audio | 57 | 54.720 | 43 fehlende 20-ms-Positionen zwischen beobachteten Paketen |
| Nach Fortsetzen | 76 | 72.960 | Eine fehlende 20-ms-Position und vier Abstände außerhalb des 960-Sample-Rasters |
| Ersatzkandidat noch unbestätigt | 52 | 49.920 | Durchgehendes 960-Sample-Raster |
| FM-Tuner, begrenzter Puffer | 1.000 | 960.000 | Durchgehendes 960-Sample-Raster |
| FM-Tuner, unabhängige Momentaufnahme | 89 | 85.440 | Durchgehendes 960-Sample-Raster |

Alle 1.274 Pakete wurden vollständig mit endlichen Floatwerten dekodiert.
Die gezählten Zeitlücken werden nicht als eingesparte oder gerettete Samples
ausgegeben. Sie beweisen auch keinen RTP-Netzverlust: Inbound-RTP meldete
keinen Paketverlust, während produktseitiges Verwerfen vor dem Netz und
Start-/Fortsetzungsgrenzen damit noch nicht erklärt sind. Kein Nachweis
allgemein lückenloser oder unter allen Lastbedingungen stabiler Liveaufnahme.
Einzelne Opus-Dekodierspitzen lagen über 1; daraus folgt keine Aussage über
Clipping oder die Originalwerte. Die ursprünglichen PCM-/Queue-/Clock-/XRun-
und Dateigrenzen wurden nicht geändert.

Der Empfänger hielt höchstens 1.000 Paketbelege; Netzzähler wurden unabhängig
davon gelesen. Der erste FM-Vergleich hatte einen Fehler im Testhelfer:
Zwischen zwei getrennten Lesezugriffen wuchs die Sammlung von 51 auf 52
Pakete. Der korrigierte Helfer verwendet eine gemeinsame Momentaufnahme.
Ein zweiter Leser prüfte denselben tatsächlichen Webempfänger: 89 Pakete und
89 Dekodierergebnisse, während acht weitere Pakete ankamen. Der ursprüngliche
laufende Helfer wurde dafür nicht als nachträglich aktualisiert ausgegeben.
Gespeichert wurden Paketgrößen/-hashes, Zeitmarken und Dekodieraggregate,
keine neuen Rohmedien. Screenshots wurden manuell betrachtet, keine OCR.

Der bekannte Boot-SystemUI-Hänger wurde über Wait aufgelöst. Die Test-IME
brauchte nach der Installation einen abgewarteten Registrierungsversuch.
Einige Ziehgesten im rechten Rand bewegten den Inhalt nicht; anschließend
wurde in der Inhaltsmitte gescrollt. Daraus wird keine UI-Leistungsmessung
abgeleitet. Die langen Bestandslisten erschweren die mobile Navigation.

## Erhaltung und Wiederholung

Vor/nach den Zustandswechseln wurden alle 671 alten Archivdateien und neun
alten Raumdateien nachgehasht. Sie bleiben bytegleich, einschließlich des
alten unbestätigten Reststücks. Ein neuer Raumzugang wurde regulär gespeichert
und nach dem Trennen ebenfalls unverändert erhalten: nun zehn Raumdateien,
weiterhin 671 Archivdateien. Quellen per neuer Abfrage gesperrt, Ablage aus,
Mikrofonrecht/Testflags bereinigt, ursprüngliche IMEs exakt wiederhergestellt,
Test-IME und Weiterleitung entfernt. Produkt, Webempfänger, Koordinator,
Vite, Emulator und eigener ADB-Daemon beendet; Prozess-/Portkontrolle leer,
fremde Prozesse unberührt. 28 eigene Builddateien wurden verlustfrei
komprimiert und vor/nachher anhand ihrer Hashes beziehungsweise signierter
APK-Nutzdaten geprüft. Keine Datei wurde dafür gelöscht oder verschoben.

Wiederholung nur im eigenen AVD mit ausgeschalteten realen Sensoren: frischen
lokalen Koordinator und Webraum starten; Eingangs-, Quellen- und Livefreigabe
getrennt bedienen; bestehende Originale vor/nachher prüfen. Für Start/Fortsetzen
einen neuen Empfängerausschnitt erfassen, RTP-Abstände und getrennte Netz-/PLC-
Zähler auswerten. Nach Abschluss UI-Trennen und tatsächliche Besitzer-Joins
prüfen, anschließend Freigaben und eigene Testdienste zurücksetzen. Alte
Raumzugänge nicht mit einem neuen flüchtigen Signierschlüssel öffnen.

Lokale Belege: `work/task155-android-live-audio-check.json`,
`work/android-live-audio-runtime/`,
`work/task155-android-live-audio-process-cleanup-final.json` und
`work/task155-android-live-audio-verification.json`. Frühere 160 Clienttests,
APK-/Signatur-/Profilprüfungen bleiben Referenzen; keine frischen Unit-,
Kern-, Server-, Websuiten oder normalen Windows-/Apple-Builds behauptet.
Nächster Schritt: die frühen Android-RTP-Lücken nach Start/Fortsetzen mit
begrenzten Diagnosen eingrenzen, ohne Originalintegrität oder Queuegrenzen
abzuschwächen. Weitere SAF-/Kamera-/Ausgabe-/gemischte Parität und physische
Edge-/OEM-/API26–35-/Apple-Nachweise bleiben offen.
