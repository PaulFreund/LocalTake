# macOS H.264 receive and display

Stand14.11.2026, TASK-0155 /399. Die neue plattformgemeinsame Raumprüfung besteht auf ENVY mit der normalen Windows-Plattformwahl und dem tatsächlichen Microsoft-Software-H.264-MFT. Tatsächlicher Raumaktor, Loopback-Koordinator, Store, Identitätslease, Empfangsworker und Vorschauplanung werden verwendet; erzeugte Daten gehen direkt an den Empfangsport, Unterbrechungssignale sind injiziert. Kamera und Screen liefern jeweils16 farbige320×180-Vorschauen vor und nach bestätigtem Resume, insgesamt64 Eingaben/Bilder aus32 gesicherten erzeugten Edge-WebRTC-Paketen. Alle RTP-/Empfangszeiten bleiben exakt, vier tatsächliche Decoderdestruktoren kehren auf ihrem jeweiligen Besitzerthread zurück. Die Lease und Steuerungsbindung bleiben bis zum Worker-Join erhalten; kurze Unterbrechung öffnet nicht automatisch, alte Quelle bleibt nach Resume ungültig, Raum/Teilnehmer/Roomdatei bleiben identisch. Geprüfte Farbstichproben weichen höchstens fünf Codewerte von der erzeugten Referenz ab. Im A2-Lauf wurde ein nicht sofort angenommener Einspeiseversuch innerhalb der unveränderten Frist korrekt erneut angenommen; im abschließenden A3-Lauf waren keine Wiederholungen erforderlich.

67 verschiedene gezielte Rustfälle bestehen: neue ausdrücklich gestartete Raumprüfung,50 vorhandene Displayfälle,15 Lifecycle-Fälle und ein unveränderter Core-Port-Vertragstest. Fünf Opt-ins bleiben im Display-Gruppenlauf ignoriert. Windows-Inventar1408 erhält alle1407 bisherigen Namen; ein neuer Opt-in. Native-Testbuild mit13 Warnungen und einer Serverwarnung, neue Fixture ohne Warnung. Der Core-Vertrag wird tatsächlich mit rtc,originals gebaut und ausgeführt; der erste Core-Aufruf ohne rtc wählte null Fälle und zählt ausdrücklich nicht als Nachweis.

Im ersten Displaylauf scheiterten zwei vorhandene iOS-Lifecycle-Fixtures am sofortigen ersten submit. Der Port lehnt bei gehaltenem Lock absichtlich nichtblockierend ab; der vorhandene Coretest bestätigt diese Ablehnung unverändert. Ein historischer397-Einzellauf bestand die alten Fixtures, während der aktuelle A1-Gruppenlauf beide an der Erstzulassung verlor. Der korrigierte gemeinsame Fixture-Helfer lässt Zulassung und Bildausgabe innerhalb derselben bisherigen fünf Sekunden zu und erhält dabei die identischen Nutzdaten, Zeitstempel und ursprüngliche Empfangszeit. Alle anschließenden Identitäts-/Lease-/Join-/Resume-/Drop-Prüfungen bleiben exakt; keine Ignore-Regel oder Frist abgeschwächt.402 von403 ausgewählten alten Test-/Fixture-Dateien bleiben bytegleich; in einer Datei ändert sich nur dieser Zulassungsblock. Produktionsfunktionskörper unverändert, zusätzlich nur ein bedingter Testmodulimport.1150 Quellenpins,717 breite Nativpins einschließlich Tests/Fixtures. A3 ordnet zusätzlich nur den neuen Testmodulimport nach rustfmt um und wurde erneut gebaut sowie mit Raumprüfung/Display-/Lifecycle-Gruppen geprüft; der unveränderte Core-Vertrag bleibt A2 mit rtc,originals. Danach werden ausschließlich Dokumente aktualisiert.

PRIDE ist diesmal per SSH zweimal im Timeout und per Ivy service_unavailable/not_executed. Deshalb kein neuer Mac-/iOS-Build oder -Lauf: Der gemeinsame Raumtest ist für Windows/macOS eingebunden, auf Mac noch ungebaut/unausgeführt. Der tatsächliche Apple-Hardwaredecoderbeleg bleibt398 und betrifft den direkten Codec, nicht diese Raumprüfung. Normale unsignierte App-/Paketartefakte bleiben397 mit separat belegter späterer cfg-Formatierung; kein neuer normaler Paketbuild399. Windows-/Android-Artefakte lokal erneut exakt, Apple-Artefakte zuletzt398 aus der Ferne geprüft.

Das ist kein neuer RTP-Medien-, Mischplattform-, physischer Geräte-/UI-/Ausgabe-/OS-Lifecycle- oder Originaltransfer-/Exportnachweis. Reale Apple-/Android-Laufzeit, iOS-Screen-Senden, WAN/TURN, UHD-/Dauerlast und Release/Archiv bleiben offen; gestrichene Web-Handy-/Wärmeprüfungen bleiben gestrichen. Nächster unabhängiger Implementierungspunkt ist iOS-Screen-Senden; den vorbereiteten gemeinsamen Raumtest auf PRIDE nachholen, sobald der Host wieder erreichbar ist. Gesamtauftrag Todo. Nachweise: work/task155-turn399-checkpoint.json, audit.json, fixture-finding.json, core-feature-finding.json, a2-tests.json und input-provenance.json mit demselben Präfix. Frühere Fehler, Artefakte, .env, Cargo.lock und Originale bleiben erhalten. Keine Anhänge, Installation, Veröffentlichung, Browser-/UI-/Sensor-/Audioausgabe- oder Originalspeicherstarts.

Die neue Probe steht in tests/native-video-room/worker_tests.rs. Sie delegiert an video_display::backend(), also die normale Plattformwahl/Decoderkonstruktion auf dem normalen Empfangsworker. Auf Mac würde diese Auswahl den vorhandenen VideoToolbox-Adapter öffnen.399 wurde ausschließlich der Windows-Zweig ausgeführt. Ein beobachtender Besitzer hält das tatsächliche Decoder-Drop vorübergehend an; er ersetzt weder Decoder, Worker noch Raumaktor. Für einen tatsächlichen Mac-Lauf sind ein frischer Testbuild und eine neue eigene work/native-video-room-runtime-…-Wurzel mit gesichertem web-input.json erforderlich; LOCALTAKE_NATIVE_VIDEO_ROOM_ROOT setzen und den exakten Opt-in video_display::worker_tests::generated_camera_screen_normal_backend_worker_lifecycle_resume mit --exact --ignored --nocapture --test-threads=1 ausführen. Kompilierung vor zeitabhängigen Prüfungen beenden.

## Historischer Stand vor399

Stand14.11.2026, TASK-0155 /398. Der tatsächliche gemeinsame Apple-Empfangsdecoder besteht jetzt auf PRIDE (arm64, Mac-SDK27.2, Mindestziel12) die ausdrücklich optierte Hardwareprüfung. 32 gesicherte, ausschließlich erzeugte Edge-WebRTC-Zugriffseinheiten für Kamera und Screen werden in vier neu geöffneten Sessions insgesamt64-mal durch den unveränderten Produkt-Native-Adapter und gemeinsamen Codec dekodiert. Hardwareanforderung und typisierte SDK-Bestätigung bleiben zwingend. Alle64 tatsächlichen Callback-Verarbeitungstokens sind exakt zugeordnet und verbraucht; RTP-/Empfangszeit bleiben erhalten, eine nicht vorhandene RTCP-Senderzuordnung bleibt None.

48 echte NV12-Bilder werden nach schreibgeschütztem Lock in320×180-RGB-Vorschauen kopiert. CoreVideo meldet BT.709 Limited/sRGB; keine dieser Kopien ist diagnostisch grau. Kamera-Farbstichprobe185/52/115 gegenüber erzeugter Referenz187/51/119, Screen33/153/68 gegenüber34/153/68; größte geprüfte Abweichung vier Codewerte. Acht verdeckte und acht veraltete Bilder werden vor der Pixelkopie übersprungen.64 tatsächliche Rust-Bildbesitzer werden einmalig abgegeben; vier reale Registration-Destruktoren kehren nach Warten/Invalidieren/Freigeben zurück. Diese Besitzerzähler sind kein Audit sämtlicher interner SDK-Referenzen und keine physische Monitor-/Farbkalibrierung.

59 verschiedene Mac-Rustfälle bestehen: die neue ausdrücklich gestartete Hardwareprüfung,44 vorhandene Displayfälle (zwei Opt-ins im Gruppenlauf ignoriert) und14 vorhandene Lifecycle-Fälle. Tatsächliches Mac-Inventar1336; das Windows-Inventar1407 ist ein anderer Plattformumfang und wird nicht als identische Liste verglichen. Testbuild Exit0 mit25 nativen und einer Serverwarnung, neue Fixture ohne Warnung. SDK-ABI, aktuelle Compilerabhängigkeiten, Hardwareausgabe und Abschlüsse sind unabhängig geprüft. Alle402 vorher ausgewählten Testdateien bleiben bytegleich; nur ein bedingter Mac-Testmodulimport kommt zur vorhandenen Native-Datei hinzu. Produktionsfunktionskörper unverändert, keine Decoderkorrektur erforderlich.

Der erste Mac-Testbuild scheiterte an einer im übertragenen Manifest fehlenden vorhandenen Testhilfsdatei. A2 ergänzt75 vorhandene Rust-/Fixture-Dateien (716 breite Manifestpins), erhält den Fehlversuch und verwendet nur dessen Compiler-Cache erneut; keine alten Testkörper, Fristen oder Ignore-Regeln geändert.1149 ausgewählte aktuelle Quellenpins. Alle ausgeführten Produkt-/Testquellen bleiben nach dem erfolgreichen Build/Lauf exakt; Dokumente werden danach aktualisiert. Die vier normalen unsignierten App-/Paketbuilds bleiben die historischen397-A1-Artefakte mit separat belegter anschließender cfg-Formatierung.398 behauptet keinen neuen normalen Appbuild. Nur das lokale Testprogramm trägt die automatische Ad-hoc-Linkersignatur ohne Zertifikat/Konto.73 Text-/Metadatennachweise wurden lokal gesichert; das Mac-Testprogramm und App-Buildartefakte bleiben auf PRIDE, keine Anhänge.

Das ist tatsächliche Mac-VideoToolbox-Decodierung aus gespeicherten erzeugten Daten, keine neue Browseraufnahme, kein UI-/Sensor-/Audio-/Originalspeicherstart und kein iOS-Runtimebeleg. Reale Geräte-/Ausgabe-/UIKit-/Datei-/Routen-/Lifecycle-/Mischplattform-, iOS-Screen-Sende-, WAN/TURN-, UHD-/Dauerlast- und Release-/Archivabnahme bleiben offen. Nächster unabhängiger Schritt: den tatsächlichen Apple-Hardwaredecoder im Raum-Empfangsworker mit erzeugten H.264-Daten und Unterbrechung/Schließen/Wiederaufnahme prüfen. Web-Handy-/Wärmeprüfungen bleiben gemäß Nutzerentscheidung gestrichen. Gesamtauftrag Todo. Nachweise: work/task155-turn398-checkpoint.json, apple-audit-a2.json (maßgeblich), apple-original-index.json, test-preservation.json und input-provenance.json mit demselben Präfix. Ein früher Arbeitsaudit mit irrtümlich null gezählten JSON-Warnungen ist erhalten; der maßgebliche Audit zählt die tatsächlich auf stderr gerenderten26 Warnungen.

Die neue Probe liegt in tests/macos-video-decoder/native_tests.rs und wird nur mit cfg(test) auf macOS eingebunden. Sie delegiert Session-Start, Decode und Pixelkopie an die tatsächliche Native-Implementierung. Ein schmaler Beobachter hält die Bildbesitzer und erfasst die unveränderten Callback-CMTime-Werte; er ersetzt weder VideoToolbox noch CoreVideo. Ein ungültiges erstes Paket wird vor jedem SDK-Sessionstart abgewiesen; der gemeinsame Fehlerzustand bleibt danach geschlossen.

Reproduktion auf einem vorhandenen Mac mit Hardwaredecoder und gesicherten erzeugten Eingaben: cargo test -p localtake-native --bin localtake-native --offline --locked --no-run -j2. Das erzeugte Testprogramm mit LOCALTAKE_APPLE_DECODER_ROOT auf ein neues direktes Unterverzeichnis von work (Name apple-decoder-runtime-…, Datei web-input.json) und dem exakten Testnamen video_display::macos::native::native_tests::actual_generated_h264_tokens_pixels_skip_and_teardown sowie --exact --ignored --nocapture --test-threads=1 starten. Die Eingabe muss zwei erzeugte16-Einheiten-Fälle und die drei geprüften Herkunftsflags enthalten; Beleg native-proof.json wird ausschließlich neu erstellt. Für398 sind Quell-/Eingabehashes und alle tatsächlichen Argumente in den genannten Nachweisen gesichert. Compiler beenden, bevor zeitabhängige Tests laufen. ARM64-Linker-Ad-hoc für das Testprogramm beibehalten; normale Apppakete bleiben unsigniert.

## Historischer Stand vor398

Stand14.11.2026, TASK-0155 /397. Der native iOS-Client ist jetzt für Kamera- und Screenempfang an den vorhandenen gemeinsamen VideoToolbox-Adapter angeschlossen. iOS wird in H.264-/Apple-Modulen, Backendwahl und beiden Empfangsverfügbarkeiten berücksichtigt. Der bisherige Validator, CMTime-/RTP-Vertrag, Bildbesitz, begrenzte Vorschau und konservative Farbauswahl bleiben erhalten; Meldungen des gemeinsamen Adapters heißen jetzt Apple. Hardwaredecodierung bleibt erforderlich. Die beiden Decoder-Hardware-Schlüssel sind laut Apple ab iOS17 verfügbar und bestehen die tatsächliche Header-/Block-/Verfügbarkeitsprüfung bei Mindestziel17.0 gegen iPhoneOS- und Simulator-SDK27.2.

| Plattform | Tatsächlicher normaler Build397-A1 | Offene Laufzeitabnahme |
| --- | --- | --- |
| Windows x64 | Debug, Standardfeatures/dev-debug0, fünf Warnungen | Reale Sensoren/Ausgabe, WAN/TURN, UHD-/Dauerlast, Release/Archiv |
| Android ARM64 | Normale unsignierte APK, min26/target36/NDK30;19 Rust-/drei Java-Optionswarnungen | Reale JNI-/MediaCodec-/Projektions-/Geräte-/Lifecycle-/Mischsitzung |
| macOS arm64 | Normaler unsignierter Debugbuild, SDK27.2/min12;26 Warnungen | Tatsächliche VideoToolbox-Bilddekodierung, Geräte/Ausgabe/Lifecycle/Mischsitzung |
| iOS arm64 | Vollständiges unsigniertes iPhoneOS-Xcode-Debugpaket, SDK27.2/min17;71 Rust-Warnungen | Tatsächlicher Decoder/Hardware/Bildausgabe, UIKit-/Geräte-/Datei-/Routen-/Lifecycle-/Mischsitzung; Screen-Senden offen |

Beide Apple-Cargo-/Workerabschlüsse und Xcode-iPhoneOS jeweils Exit0; keine laufenden Buildgruppen. Normale Compilerabhängigkeiten bestätigen H.264, gemeinsamen Codec, Native/FFI und Zeitzuordnung auf iOS und macOS. ARM64-iOS-Scheibe des Pakets ist bytegleich zum tatsächlichen Cargo-Programm; Macprogramm ebenfalls. Plattform, SDK, Mindestversion und fehlende Appsignaturen sind unabhängig geprüft. Windows-PE und Android-APK/ELF sowie tatsächliche JNI-Einstiege sind geprüft. Der Simulator-Paketnachweis bleibt historisch371;397 prüft dort nur SDK-Syntax/Verfügbarkeit. Kein Release-/Archivlauf, App-, Geräte- oder Sensorstart. Apple-Buildartefakte wurden nicht übertragen oder angehängt.

65 verschiedene gezielte Rusttests bestehen:50 Displaytests einschließlich zwei neuer Lifecycle-Fälle plus15 vorhandene System-Lifecycle-Fälle; vier ausdrückliche Display-Opt-ins ignoriert. Die neuen Fälle führen den wirklichen Raumaktor, Koordinator, Store, Identitätslease, Empfangsworker und gemeinsamen Apple-Codec mit synthetischer Session aus. Sowohl Kamera als auch Screen liefern ein erzeugtes Bild; eine gehaltene Decoderdestruktion hält die Lease und Bindung. Kurze Suspend-/Resume-Signale schließen die alte Generation, Freigabe erfolgt erst nach tatsächlichem Join, der alte Sender wird abgewiesen und nur bestätigtes Resume öffnet dieselbe Identität erneut. Keine UIKit- oder VideoToolbox-Ausführung folgt aus diesen portablen Fällen. Inventar1407 erhält alle1405 Namen.398 alte Testdateien,397 davon bytegleich; in einer Datei kommt nur der neue Modulimport hinzu, alte Körper/Fristen/Ignore-Regeln bleiben exakt.

Der eigenständige Metadatenvertrag läuft jetzt zusätzlich auf echtem CoreVideo:441 Kombinationen, vier bekannte und437 unbekannte;441 Nachbarpufferprüfungen, neun Wechsel und2496 einmalige Freigaben bei2673 Anfragen. Die exakt extrahierten Produktfragmente und Ergebniswerte stimmen mit dem Windows-CF-Modell überein. Das sind erzeugte64×64-Puffer und tatsächliche CF-Attribute, keine Videodekodierung, Pixel-/Layout-/Monitorprüfung oder iOS-Laufzeit. Die erste absichtlich unsignierte ARM64-Prüfdatei wurde beim Start per SIGKILL beendet; ihre fehlende Signatur ist gesichert. Die korrigierte Prüfhilfe behält und prüft die automatische lokale Ad-hoc-Linkersignatur nur für ihr erzeugtes Prüfprogramm, ohne Zertifikat/Konto. Normale App-/Paketartefakte bleiben unsigniert. Apple dokumentiert diese Ausführungsanforderung; siehe docs/ios-video-decoder.md.

Builds und Unit-Binärdatei stammen aus A1, Funktionstests aus A2 (nur die Standalone-Linkerprüfhilfe geändert). Danach wurde ein einziges cfg-Attribut formatiert: identische Tokens und Funktionskörper, rustfmt-Prüfung Exit0. Die Quellenpins unterscheiden diesen abschließenden Formatstand ausdrücklich vom tatsächlichen Build-/Teststand; kein neuer Build nach dieser reinen Formatierung behauptet. Breites älteres Nativmanifest630:625 Dateien gleich, vier Produktionsdateien plus ein Testmodulimport geändert. Das aktuelle640-Dateien-Manifest enthält auch Prüfhilfen. Keine Gleichsetzung aller Manifestdateien mit Produktion.1148 aktuelle,1147 vor Dokumentergänzung ausgewählte Quellenpins.

Gesamtauftrag weiter Todo. Nächster unabhängiger Schritt: tatsächlichen gemeinsamen Apple-VideoToolbox-Decoder mit gesicherten erzeugten H.264-Zugriffseinheiten, Ausgabetokens, Pixeln, Skip und Freigabe prüfen; Apple-SDK-/CoreVideo-Metadatenbelege ersetzen das nicht. Reale iOS-Geräte- und gemischte Plattform-, WAN/TURN-, UHD-/Dauerlast- und Release-/Archivabnahme bleiben offen. Web-Handy-/Wärmetests bleiben gemäß Nutzerentscheidung gestrichen. Frühere RTC-/Original-/Transfer-/Exportnachweise wurden397 nicht wiederholt. .env, Cargo.lock, Originale und ältere Artefakte bleiben erhalten. Nachweise: work/task155-turn397-checkpoint.json, review.json, post-format-verified.json, apple-original-index.json sowie windows-audit.json/android-audit.json mit demselben Präfix. Keine Anhänge. Details: docs/ios-video-decoder.md.

## Historischer Stand vor397

## Current metadata contract /396

The product reader itself is unchanged. The standalone driver extracts exact
source bytes for the shared Color/Transfer enums, the existing CF Retained
owner, and the complete receive color function. It hashes the fragments and
compiles them with Rust1.99.1 against a clearly named scripted CF boundary on
ENVY. This is deliberately separate from a full crate or application build.

The441-way Cartesian fixture combines missing values, supported and unsupported
strings, CF-number/boolean models, HDR transfers, and alternate matrices and
primaries. Only four explicit combinations are known;437 remain Unknown. Every
read queries all three per-buffer keys. A second independently described buffer
is checked441 times, and nine in-place transitions test that no old or other
buffer's metadata supplies missing tags. All2496 returned +1 references release
exactly once across2673 queries. Distinct equal-valued string objects exercise
value comparison. Saved Color results survive subsequent attachment changes.
These checks do not copy pixels, execute the read-lock/layout path, or decode
H.264. The420v layout/range admission outside the extracted color function is
unchanged and is not qualified by this metadata-only fixture.

Two work-only mutants compile and fail the intended assertion: treating missing
metadata as known and omitting alternate CF releases. Repository production
sources are unchanged. A1's strict compile found unused full-range enum variants
in this narrow fixture; A2 explicitly checks both alternatives instead of
suppressing warnings. A2 and A3 compile/run without warnings; source fragments
and result bytes match. A3 also exercises a null environment pin. ENVY .env and
Cargo.lock are checked separately and remain exact.

Run the standalone driver with a fresh pinned configuration:

`node scripts/native-macos-receive-color.mjs <config.json>`

Configuration fields are root (a fresh direct work child named
macos-receive-color-runtime- plus32 lowercase hexadecimal characters), snapshot
(a filePin), and rustc (a filePin for the existing real Rust1.99.1 compiler).
The source snapshot contains sources (filePin entries for the exact selected
sources), cargoLock (a filePin), and env (a filePin or explicitly null). Use null
on a remote Mac; no environment file is required or transferred. Existing
successful configs are immutable evidence and must not be reused. Current ENVY
config is work/task155-turn396-a3-config.json; it exercises the scripted backend.

On macOS, the separate backend is selected at compile time. It uses actual
CoreVideo synthetic64×64 420v buffers, mutable copied strings and number/boolean
attachments; no camera, screen, microphone, application or VideoToolbox decoder
is opened. The driver first compiles tests/macos-receive-color/abi.c against the
installed Apple SDK, then links the narrow Rust fixture without ad-hoc signing.
This path has not run: current SSH to PRIDE times out and Ivy reports the service
unavailable. A Windows-host unlinked metadata check of the exact Rust body, with
only the two framework link attributes removed in work and a synthetic cfg,
checks Rust types only. It proves neither Apple ABI nor a native Mac build.

The full reader/native-FFI/encoder-owner source files still match their historical
Mac377 inputs. Mac377 remains the latest normal macOS build, SDK27.2/min12 with
26 warnings; current full Mac runtime/color qualification remains open. Current
48 display tests use the immutable395 unit binary with exact code/test inputs,
four opt-ins ignored; the1405-name inventory is unchanged. All394 old test files
and630 broad native files are exact, with no new normal package build.

Apple documents that a copied attachment is retained and must be released,
that attachments may have any CF type, and that CFEqual compares both type and
value. The fixture models these contracts; it does not derive new runtime
claims from the documentation:

- [Copy and ownership](https://developer.apple.com/documentation/corevideo/cvbuffercopyattachment(_:_:_:)?language=objc)
- [Attachment types and retain behavior](https://developer.apple.com/documentation/corevideo/cvbuffersetattachment(_:_:_:_:))
- [CF value equality](https://developer.apple.com/documentation/corefoundation/cfequal(_:_:))
- [Pixel format choices](https://developer.apple.com/documentation/technotes/tn3121-selecting-a-pixel-format-for-an-avcapturevideodataoutput)

The next independent feature is iOS inbound video: video_display.rs currently
omits iOS from decoder module/factory and receive availability. No iOS receive
implementation or qualification is claimed here. Earlier access-question and
uncompiled-platform statements below are historical, not current task state.
See work/task155-turn396-checkpoint.json for continuation; no attachments.

## Historical initial implementation

The existing room video receiver and its Slint binding select a VideoToolbox
decoder on macOS. Camera and screen reception keep the existing controls, peer
limits, decode owner, frame schedule and disconnect join. The receive control
starts enabled, as it already does on Windows; this is not a change to capture
permissions or the separate speaker opt-in. No new UI or media transport is added.

The first complete Annex B access unit must be an IDR with exactly one SPS and
PPS. The existing core SPS validator admits progressive 8-bit 4:2:0 Baseline,
visible dimensions from 48 pixels through 1280 by 720, and only right/bottom
cropping. Each parameter set is limited to 4096 bytes, the complete input to
1 MiB and NAL count to the existing 256 limit. Duplicate or changed parameter
sets, unsupported NALs, malformed framing and disagreement between IDR and the
key marker fail before native input. The existing configuration parser strips
parameter sets from the AVC sample and writes explicit four-byte NAL lengths.

The owner creates a retained format from the SPS/PPS, compares SDK coded and
presentation dimensions, requests hardware decoding and NV12 video-range output,
and requires a typed using-hardware readback. Unsupported hardware or format
fails explicitly. The format and native session remain owned by that same
worker. CoreMedia allocates the compressed block; the owner copies Rust bytes
into it and creates one ready sample with exact processing time. No borrowed
Rust allocation is handed to a retaining SDK object.

Decode uses an escaping output block with asynchronous and temporal flags clear.
Each call has its own owned delivery state and one-slot channel, shared with the
existing encoder bridge. Before block2 type erasure, its captures must be
`Send + Sync`. The block retains one immutable image and its actual returned
CMTime values. It performs no pixel copying, UI access or storage work. Missing,
duplicate, dropped, failed or unsupported-flag output fails admission. Late output
cannot use another call's channel. The image is read only by the consuming owner;
the optional SDK permission to modify an image is never used.

The existing bounded timestamp association records an input only after successful
native decoding. It matches output by its exact processing token, preserving the
original RTP value, sender metadata and receive instant through wrap and skips.
Invalid, rounded or unmatched timestamps fail. An unavailable canonical duration
is accepted without inventing one; a returned valid duration must match the
processing interval. Display-skipped and stale images still advance reference
decoding, then release without RGB conversion. They acquire no new receive age.

The owner confirms NV12 dimensions, two plane shapes, stride limits and bounded
extents under a read-only CoreVideo lock. Native buffer data is limited to 4 MiB
and strides to 4096 bytes; these checks happen after SDK allocation and do not
measure or bound all native memory. Only permitted right/bottom cropping and row
padding are removed. The existing thumbnail converter bounds RGB output to
320 by 180 while preserving aspect ratio. BT.709 primaries, a recognized
BT.709/sRGB transfer and BT.601/709 matrix must all be present for color. Unknown
metadata uses the existing explicit monochrome diagnostic. Unlock failure rejects
the frame; no decoded image is modified.

WaitForAsynchronousFrames precedes result consumption and session invalidation.
Invalidation is not assumed to join callbacks: their owned captures remain valid
if delivery outlives the native owner. The existing disconnect path retains its
binding until the actual worker has finished destruction. Native calls can block;
this implementation provides no cleanup deadline, throughput, latency, thermal
or energy measurement.

Synthetic tests run on Windows through an injected session and the actual room
worker. They cover AVC validation, exact time association, skipped/stale images,
failure retention, padded/cropped NV12, color fallback, thumbnail bounds and a
held decoder destruction during disconnect. The existing Windows codec roundtrip
and common scheduling cases run alongside them. Synthetic NALs do not prove
image decoding by VideoToolbox. Concrete Mac Rust/FFI, by-value block ABI,
hardware, SDK image layout, color metadata and callbacks remain uncompiled and
unexecuted on ENVY. The Apple-header fixture checks SDK types, scalar layout,
constants and API/block signatures when run on a Mac; it has not run here.

When the existing Mac access question #264 is answered, first run
`sh scripts/native-macos-devices-check.sh` there, optionally with `--offline`
for an existing dependency cache. The script builds and runs synthetic cases;
it does not start the app, a device, a window, signing or installation. Capture
factories and source selection remain unavailable until their separate native
validation is complete. Existing question #261 covers the real Edge folder,
Pixel and thermal evidence.

- [Apple decode output handler](https://developer.apple.com/documentation/videotoolbox/vtdecompressionoutputhandler)
- [Decode with an output handler](<https://developer.apple.com/documentation/videotoolbox/vtdecompressionsessiondecodeframe(_:samplebuffer:flags:infoflagsout:outputhandler:)>)
- [Wait for native frames](<https://developer.apple.com/documentation/videotoolbox/vtdecompressionsessionwaitforasynchronousframes(_:)>)
- [H.264 parameter-set format](<https://developer.apple.com/documentation/coremedia/cmvideoformatdescriptioncreatefromh264parametersets(allocator:parametersetcount:parametersetpointers:parametersetsizes:nalunitheaderlength:formatdescriptionout:)>)
- [Mac video encoder and shared ownership](macos-video-encoder.md)
