# LocalTake – Prüf- und Übergabestand vom 17.11.2026

TASK-0155: Der vereinbarte Implementierungsumfang für Web, Windows, macOS und Android ist zur Nutzerprüfung fertig. Dieser Stand ersetzt widersprechende offene Restlisten in älteren chronologischen Nachträgen. Physische Handy-/Wärmetests sind durch Nutzerkommentar 759 gestrichen; die fertigen nativen Apps prüft der Nutzer selbst. iOS bleibt gemäß 858 zurückgestellt. Die beauftragte UI/UX-Neugestaltung aus 927 ist ein eigener Folgeauftrag.

## Plattformen und tatsächliche Abdeckung

| Plattform | Gebauter Kandidat | Automatische und normale Laufzeitnachweise | Grenze |
| --- | --- | --- | --- |
| Web | Bestehende Vue-Implementierung, bereits in 354 ausgerollt | Persistierte Raum-/Teilnehmeridentität, Wiederaufnahme, Commit-/Transferbelege; echte Windows-Dateidialoge 344–347. Zahlreiche gemischte normale und Kernläufe, zuletzt gegen Mac490c. | Kein neuer Rollout in 490. Keine physische mobile Edge-/Wärmeabnahme. |
| Windows x64 | Normaler B11, Defaultfeatures, 49.267.200 Byte | B11: normaler Raum-/Qualitätsabgleich nach Koordinatorersatz. B10: Aufnahme, Stop, Transfer, Export und Prozess-/Koordinatorwiederaufnahme. B8: normale Viererteilnehmerräume mit sechs Peer-Paaren in beiden Hostrollen. Installierter B11 auf AMBOSS: natives Fenster beobachtet, normal geschlossen, tatsächlicher Exit 0 über gehaltenen Prozesshandle. | Frühere B8-/B10-Medienbelege werden nicht als neuer B11-Vollmedienlauf ausgegeben. Keine neue physische Kamera-/Audio-, WAN/TURN-, UHD- oder Dauerlastabnahme. |
| macOS ARM64 | Normaler Mac490-warmup-b1, Defaultfeatures, ad hoc signiertes Entwicklungsbundle; 96.771.856 Byte | Tatsächlicher Mac-Build und 402 Bildschirmtests erfolgreich. Normaler SCK-Systempicker auf eigenes Testfenster, gemischter Zweierraum, Aufnahme/Stop, direkte Gastoriginale und normaler Sitzungsexport unabhängig geprüft. App, Fixture, Proxy und Wachhalter regulär beendet. Kopie unter `~/Applications/LocalTake.app` byte- und signaturgeprüft installiert. | Neuer Normalfall prüft eine synthetische Bildschirmspur und Web-Gastaudio/-video. Kein neuer vollständiger Pixel-/Farbdecode, kalibrierter Audio-/Videoabgleich oder physischer Kamera-/Mikrofonpass. |
| Android ARM64 | Normaler A9, 37.065.425 Byte, bestehender Debugschlüssel | Aktueller ARM64-Build, v2/v3-Signatur, enthaltene Bibliotheken und 16-KiB-ELF-/ZIP-Ausrichtung geprüft. Früherer normaler A6-AVD-Lauf: 64,052480 s, 31 Bildschirmsegmente, 67 übertragene Dateien / 2.725.073 Byte. | A6 ist ein synthetischer API36-AVD mit ARM64-Übersetzung, kein physisches Gerät und kein aktueller A9-Lauf. Bei neuer Prüfung kein angeschlossenes Gerät; keine identischen AVD-Fehlstarts wiederholt. Aktuelle Geräteprüfung liegt beim Nutzer. |
| iOS | Vorhandene Quell-/Buildarbeit historisch erhalten | In diesem Abschluss nicht erneut abgenommen. | Gemäß 858 erst nach Windows/Android/macOS und Zufriedenheit des Nutzers fortsetzen. |

Die letzten Änderungen in 490 betreffen ausschließlich Mac-Produktmodule und Testquellen. Windows B11 und Android A9 enthalten den aktuellen gemeinsamen Kern; diese Mac-Korrektur verändert ihre normalen Produktpfade nicht. Alle Kandidaten, Rohbelege und alten Fehlerbestände bleiben erhalten.

## Funktionsumfang und Wiederaufnahme

Der gemeinsame Rust-Kern und die Slint-Oberfläche enthalten Raumzugang/Einladung, stabile Identitäten, Chat, Hostqualität, Aufnahme-/Stopsteuerung, getrennte Original-/Livefreigaben, Vorschau/Liveempfang, direkte bestätigte Originalübertragung sowie Teilnehmer-/Sitzungsexport. Native Medien-, Geräte-, Berechtigungs-, Datei- und Lifecycle-Anbindungen sind plattformspezifisch. Die Plattformtabelle unterscheidet diese implementierten Pfade von den tatsächlich ausgeführten normalen Fällen; sie behauptet keinen vollständigen physischen Pass jeder Quelle auf jeder Plattform.

| Wiederaufnahmefall | Beobachtetes Verhalten | Beleg auf ENVY |
| --- | --- | --- |
| Hostneustart nach bestätigtem Transfer | Dieselben Identitäten und Originale; keine zweite Übertragung oder Abschlussbestätigung; Quellen benötigen neue Freigabe. | `work/task155-turn484-resume-verification.json` |
| Empfängerabbruch im Teiltransfer | 24 gespeicherte Dateien unverändert wiederverwendet; zwei unbestätigte Reste erhalten; alle 95 Dateien danach hashgenau. | `work/task155-turn485-case-verification.json` |
| Senderabbruch im Teiltransfer | 21 Dateien wiederverwendet, 43 nachgefordert; 64 verifiziert; genau eine dauerhafte Abschlussbestätigung. | `work/task155-turn486-case-verification.json` |
| Peer-Neuaufbau während Aufnahme/Transfer | Vier Teilnehmer/sechs Paare im Kernfall; übrige Verbindungen und Take-ID bleiben erhalten. | `work/task155-turn452-runtime-audit.json` |
| Koordinatorverlust im normalen Take | Gleiche Identitäten/Segmente, expliziter Teilbestand und getrennte Epochen; Transfer und normaler Export geprüft. Qualitätsreset behoben und mit normalem B11 nachgewiesen. | `work/task155-turn488-coordinator-verification.json`, `work/task155-turn488-quality-runtime-verification.json` |
| Exportkonflikt oder Prozessabbruch | Vorhandene bestätigte Dateien bleiben erhalten; erneuter normaler Export ergänzt fehlende Dateien ohne falschen Abschluss oder Duplikate. | `work/task155-turn449-repeat-verification.json`, `work/task155-turn450-resume-verification.json` |

Die endliche Zusammenführung steht in `work/task155-turn490-resume-coverage.json`. Nicht erfasste oder vor hartem Abbruch nicht dauerhaft geschriebene Samples werden nicht rekonstruiert. Reconnect bedeutet keine garantierte Hintergrundaufnahme bei Suspend. Teilbestände bleiben als solche sichtbar; Originalfreigabe und bestätigter Export sind getrennte Entscheidungen.

## Mac-Korrektur und Vergleich

Bei gleicher 720p-/30-fps-Obergrenze und eigener synthetischer Fensterquelle war der Originaleingang vorher nach 48,26 s voll (`ingress-capacity`). Ein anderer Vorlauf schrieb 85,47 s ohne Loss, blieb aber wegen rund 336 ms Startlücke unvollständig. Diese Bestände bleiben Fehlbelege.

Der Originalpfad reserviert nun bis zu zwölf Bilder unter der unveränderten UHD-Bytegrenze von 99.532.800 Byte; für UHD bleiben es drei. Die normale Vorschau bleibt bei drei Plätzen. Der SDK-Start darf nach einem authentischen gemeinsamen Startbefehl höchstens 500 ms vor der exakten Take-Grenze anlaufen. Vor dieser Grenze werden keine Pixel kopiert oder Originalordinale vergeben. Reihenfolge, exakte Zeit-/Stopprüfungen und terminaler Loss bei erneutem Druck bleiben erhalten.

Der korrigierte normale Mac490c-Take speichert 56 Segmente / 1.965 Bilder / 11.899.124 Byte über 113,797102 s als vollständig, ohne Loss-Meldung. Das erste Originalbild liegt 1,064 ms nach der Startgrenze. 30 fps sind eine Obergrenze, keine behauptete konstante Bildrate. Der reguläre UI-Stop beendet den Take; der spätere Sicherheitstimer fand ihn bereits beendet und löste keinen zweiten Stop aus.

Alle 267 Gastdateien / 43.946.567 Byte entsprechen dem Manifest. Der normale Sitzungsexport enthält zwei vollständige Teilnehmer, drei Medien mit 55.687.191 Byte und 239 bytegenau kopierte Metadatendateien. Alle 169 Segmentdeskriptoren und Payload-Hashes, Exportreferenzen und Uhrprojektionen wurden unabhängig geprüft: 169 zugeordnet, 0 nicht zugeordnet, 155 mit gebundenem Zusatzbeleg. Zwölf native und 21 Gast-Uhrbeobachtungen sind erhalten; die Projektionsgrenze bleibt 15 Sekunden.

Dies ist kein CPU-/Akku-/Wärmebenchmark, kein kalibrierter gemeinsamer Schnittzeitstrahl und keine angewandte Driftkorrektur. Der Export unterstützt weiterhin das ausdrücklich begrenzte flache AVC-Profil ohne Bildumsortierung; andere Profile werden abgewiesen. Originale werden durch diesen Export nicht freigegeben.

## Prüfbelege und Lieferung

ENVY: 398 betroffene Tests bestanden, drei bestehende ausdrücklich gestartete Integrationsrunner ignoriert; tatsächlicher Exit 0. Mac: alle 402 Bildschirmtests sowie normaler Build erfolgreich. Der erste ENVY-Gegenlauf und Fehler der Prüfskripte sind gesondert erhalten; kein nachträglicher Erfolgsstempel für diese Läufe. Nach der erfolgreichen Korrektur keine unnötige vollständige Wiederholung aller bisherigen Suiten.

Aktuelle Belege: `work/task155-turn490-warmup-tests-b2-verification.json`, `work/task155-turn490-warmup-mac-build-package-result.json`, `work/task155-turn490c-native-coverage.json`, `work/task155-turn490c-transfer-audit.json`. Auf PRIDE: `evidence/task155-mac490c-export-verification.json` und `evidence/task155-mac490c-runtime-close.json` unter dem vorhandenen Task0174-Arbeitsverzeichnis. Der abschließende Checkpoint 490 verweist auf die vollständigen Inventare und Installations-/Lieferbelege.

Installiert gemäß Nutzerauftrag 831: Windows B11 auf AMBOSS mit Startmenüeintrag „LocalTake“, Mac490 auf PRIDE unter `~/Applications/LocalTake.app`. Bestehende Nutzerprofile, Aufnahmen und Zertifikate wurden nicht ersetzt. Die Android-APK ist als Datei für Main/WhatsApp beauftragt; ein Text- oder Queuebeleg allein ist kein Versandnachweis. Die aktuelle 37-MB-APK überschreitet das von Main bestätigte 8-MiB-Dateilimit; auch verlustfreie Gzip-Kompression liegt mit 16.158.198 Byte darüber. Keine Aufteilung, öffentliche Veröffentlichung oder kleinere ungeprüfte Ersatz-App.

Die unveränderte APK liegt zusätzlich hashgeprüft unter `C:\Users\freun\Downloads\LocalTake-Android-A9-2026-11-17.apk` auf AMBOSS. Mit Nutzerantwort 957 vom 17.11.2026 ist die weitere APK-Zustellung zurückgestellt und kein Abschlussblocker mehr. Ein Versand über WhatsApp wird weiterhin nicht behauptet. Der zeitlich begrenzte eigene Dateiabholpunkt wurde nach beiden Transfers geschlossen.

TASK-0155 ist damit im vereinbarten Umfang zur Nutzerreview bereit; es besteht keine offene Rückfrage oder notwendige technische Nacharbeit. Die Nachweise aus 490 bleiben unverändert. Der Abschluss in `work/task155-turn491-checkpoint.json` ersetzt ausschließlich die dort noch offene Lieferentscheidung und den Wartezustand. UI/UX-Folgeauftrag: **TASK-0218**, Opus 5.5 High auf ENVY, gemäß 927 und der ausdrücklichen Priorisierung in 957 unmittelbar als nächste Arbeit freigeben. Der frühere Abschlusslauf 490 ist beendet; an Produktquellen wird in diesem Abschlusslauf 491 nichts mehr geändert. Der UX-Auftrag hat eigene Abnahmekriterien und übernimmt die erhaltene Arbeitskopie sowie die dokumentierten Qualitäts- und Wiederaufnahmegrenzen.
