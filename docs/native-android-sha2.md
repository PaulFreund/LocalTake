# SHA2 im Android-Debugbuild

Der normale Builder `scripts/native-android-build.ps1` setzt für seinen
Android-Cargo-Aufruf `profile.dev.package.sha2.opt-level=3`. Seit Fortsetzung437
ist die Android-Client-Runtime standardmäßig auf Stufe3, einschließlich Kern,
UI und JNI. Host-Buildwerkzeuge behalten ihre Build-Override-Stufe0;
Debug- und Overflowprüfungen bleiben aktiv. Der Runtime-Vergleich folgt auf
die weiterhin nicht zuverlässig startenden App-only-Versuche A2/A3.
Der normale A4-Build bestätigt die sechs kritischen Runtime-Profile tatsächlich;
Java/Dex und C-Kopierbibliothek sind gegenüber A3 bytegleich. Ein erstes Bild
wurde bei 0,862s zugelassen, danach scheiterte der Encoder an fehlender
SPS-Chromametadatenbestätigung. Der erste App-Start hatte erneut einen
Initialisierungstimeout. Das ist kein bestandener Medien-/Leistungsnachweis.
Der anschließende normale A5-Build behält diese Runtime-Profile und liefert
tatsächlich Screen-Live mit dekodierten Webbildern. Pause funktioniert;
Fortsetzen und neue Auswahl im geöffneten Raum bleiben fehlerhaft. Die
Optimierung ist keine allgemeine Start-, Framerate-, Akku- oder Thermikgarantie.
Das optionale Feature `originals-profiling` ist im Produkt aus. Desktop- und
Releaseprofile sowie Root-Lockfile bleiben unverändert. Hashprüfungen,
Dateiformat und dauerhafte Publikationsfolge werden vollständig beibehalten.

Der [Anwendungsschalter](android-native.md) bleibt verfügbar; für eine gezielte
Stufe-0-Diagnose kann `-OptimizeNative:$false` angegeben werden. Die folgenden
historischen Messungen verwendeten noch den früheren Anwendungscode auf Stufe0.

```powershell
./scripts/native-android-build.ps1 -SignDebug
```

Der Builder schreibt Cargo-JSON-Belege nach
`work/android-build-<id>/cargo-build.jsonl`; `result.json` nennt diese Datei,
Optimierungsstufe, Paketpfad und SHA256. Der Ordner entsteht vor Cargo, damit
auch fehlgeschlagene Builds ihre Belege behalten. Die Signatur verwendet
weiterhin ausschließlich den vorhandenen Debugschlüssel.

## Tatsächlicher Produktversuch vom 06.11.2026

Eigener API-36-AVD mit zwei CPUs, 2 GiB RAM, SwiftShader und ARM64-Nativebridge
auf x86. Hostaudio und Kameras aus. Nur ausdrücklich gewählte synthetische
AAudio-Eingänge; kein Liveversand. Neuer privater Loopbackraum, derselbe
Koordinator und Teilnehmer über das reguläre APK-Update hinweg. Der bekannte
SystemUI-Hänger beim Boot wurde vor jeder Aufnahme über Wait beendet.

Ausgangs-APK `3670c08b`, optimiertes APK `1b89e490`. Unabhängig ZIP-CRC,
ARM64-ELF, 16-KiB-Ausrichtung, Activity-Einstiege und benötigte Bibliotheken
geprüft; Signatur V2/V3 gültig. 631 Cargo-Artefakte belegen die Profile:
SHA2 Stufe 3, alle anderen Stufe 0, Produkt-Profiler fehlt. Alle fünf übrigen
Paketbestandteile einschließlich Java/Dex und Ressourcen sind bytegleich.

| Produktlauf | Gesicherte Sekunden | WAVs | Finalisieren gesamt | Mittel je Segment | Queue-Spitze | Max. Queuewartezeit |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Bisher, Route 8 | 55,161542 | 28 | 32,085954 s | 1,145927 s | 671.744 Byte | 1,900570 s |
| SHA2 optimiert, Route 8 | 83,874458 | 42 | 5,115676 s | 0,121802 s | 98.304 Byte | 0,256451 s |
| SHA2 optimiert, Route 12 | 45,705208 | 23 | 2,866049 s | 0,124611 s | 90.112 Byte | 0,213050 s |

Finalisierung je gesicherter Audiosekunde: 0,581673 / 0,060992 / 0,062707 s.
Die Aufnahmen haben unterschiedliche Längen und wurden in dieser festen
Reihenfolge ausgeführt. Die Produktzähler liefern Summen und Maxima, keine
Segmentmediane oder einzelnen fsync-Latenzen. Alle Zeiten enthalten
Dateizugriffe, Nativebridge/JIT und Scheduling. Andere Hostarbeit wurde nicht
kontrolliert; fremde Prozesse blieben unberührt. Kein physischer oder Release-Benchmark.
Der vorherige endliche Dateiversuch mit wechselnder Reihenfolge ist separat
in [native-original-cost.md](native-original-cost.md) dokumentiert.

Alle drei Takes sind nach gemeinsamem Stop und tatsächlichem Besitzer-Close
Saved. Unabhängig geprüft: 93 F32-Stereo-WAVs bei 48 kHz, 8.867.578 Frames,
70.945.832 WAV-Byte, Floatwerte, Hashes, Commitbelege, Sample-/Medienfolgen,
Clock-/Epoch-/Rosterbezug und Abschlüsse. Zugelassene, entnommene und
gespeicherte Frames stimmen überein; alle Writer enden mit leerer Queue.
1 MiB / 64 Blöcke / maximal 4096 Frames sowie Sampleclock-/XRun-Prüfungen
bleiben unverändert. Kein natürlicher Überlauf in diesen drei Läufen:
frühere Route-8/12-Ausfälle sind damit nicht allgemein als behoben bewiesen.

Neun Raumdateien und 671 Archivdateien erhalten, darunter alle 365 alten
Dateien und der frühere unbestätigte Rest. Quellen gesperrt, Ablage aus,
Mikrofonrecht entzogen und Testflags entfernt, ursprüngliche IMEs exakt
wiederhergestellt, Test-IME und Weiterleitung entfernt. Produkt, Koordinator,
Emulator und ADB beendet. Keine realen Sensoren, externen Einladungen,
Veröffentlichungen oder Anhänge. Nur eigene ältere Zwischenpakete verlustfrei
komprimiert; sämtliche Datei-Hashes und Inhalte erhalten. Keine Build-,
Quell- oder Archivdatei gelöscht oder verschoben.

Belege: `work/task155-android-sha2-build-proof.json`,
`work/task155-android-sha2-proof.json`,
`work/task155-android-sha2-verification.json`. Frisch geprüft wurden der
Androidbuild, Paket-/Profilbelege, die tatsächlichen Produktläufe,
Medienintegrität und Format/PowerShell-Syntax. Für diese reine Builderänderung
wurden keine neuen Rust-Unit-, Web-, Server- oder Windowsfensterläufe behauptet.
Die unveränderten Kernquellen wurden zuvor mit 336/333 Kernprüfungen mit/ohne
Profiler geprüft. Exakter Stop-Sampleschnitt, Android-Liveaudio, übrige
Medien-/SAF-Parität sowie physische Edge-/OEM-/API26–35-/Apple-Nachweise
bleiben offen. Nächster unabhängiger Produktschritt: gleiche Eingangsnamen
verständlich unterscheiden, ohne interne Gerätekennungen anzuzeigen.
