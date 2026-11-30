# iOS incoming camera and screen video

Stand14.11.2026, TASK-0155 /399. Die neue plattformgemeinsame Raumprüfung besteht auf ENVY mit der normalen Windows-Plattformwahl und dem tatsächlichen Microsoft-Software-H.264-MFT. Tatsächlicher Raumaktor, Loopback-Koordinator, Store, Identitätslease, Empfangsworker und Vorschauplanung werden verwendet; erzeugte Daten gehen direkt an den Empfangsport, Unterbrechungssignale sind injiziert. Kamera und Screen liefern jeweils16 farbige320×180-Vorschauen vor und nach bestätigtem Resume, insgesamt64 Eingaben/Bilder aus32 gesicherten erzeugten Edge-WebRTC-Paketen. Alle RTP-/Empfangszeiten bleiben exakt, vier tatsächliche Decoderdestruktoren kehren auf ihrem jeweiligen Besitzerthread zurück. Die Lease und Steuerungsbindung bleiben bis zum Worker-Join erhalten; kurze Unterbrechung öffnet nicht automatisch, alte Quelle bleibt nach Resume ungültig, Raum/Teilnehmer/Roomdatei bleiben identisch. Geprüfte Farbstichproben weichen höchstens fünf Codewerte von der erzeugten Referenz ab. Im A2-Lauf wurde ein nicht sofort angenommener Einspeiseversuch innerhalb der unveränderten Frist korrekt erneut angenommen; im abschließenden A3-Lauf waren keine Wiederholungen erforderlich.

67 verschiedene gezielte Rustfälle bestehen: neue ausdrücklich gestartete Raumprüfung,50 vorhandene Displayfälle,15 Lifecycle-Fälle und ein unveränderter Core-Port-Vertragstest. Fünf Opt-ins bleiben im Display-Gruppenlauf ignoriert. Windows-Inventar1408 erhält alle1407 bisherigen Namen; ein neuer Opt-in. Native-Testbuild mit13 Warnungen und einer Serverwarnung, neue Fixture ohne Warnung. Der Core-Vertrag wird tatsächlich mit rtc,originals gebaut und ausgeführt; der erste Core-Aufruf ohne rtc wählte null Fälle und zählt ausdrücklich nicht als Nachweis.

Im ersten Displaylauf scheiterten zwei vorhandene iOS-Lifecycle-Fixtures am sofortigen ersten submit. Der Port lehnt bei gehaltenem Lock absichtlich nichtblockierend ab; der vorhandene Coretest bestätigt diese Ablehnung unverändert. Ein historischer397-Einzellauf bestand die alten Fixtures, während der aktuelle A1-Gruppenlauf beide an der Erstzulassung verlor. Der korrigierte gemeinsame Fixture-Helfer lässt Zulassung und Bildausgabe innerhalb derselben bisherigen fünf Sekunden zu und erhält dabei die identischen Nutzdaten, Zeitstempel und ursprüngliche Empfangszeit. Alle anschließenden Identitäts-/Lease-/Join-/Resume-/Drop-Prüfungen bleiben exakt; keine Ignore-Regel oder Frist abgeschwächt.402 von403 ausgewählten alten Test-/Fixture-Dateien bleiben bytegleich; in einer Datei ändert sich nur dieser Zulassungsblock. Produktionsfunktionskörper unverändert, zusätzlich nur ein bedingter Testmodulimport.1150 Quellenpins,717 breite Nativpins einschließlich Tests/Fixtures. A3 ordnet zusätzlich nur den neuen Testmodulimport nach rustfmt um und wurde erneut gebaut sowie mit Raumprüfung/Display-/Lifecycle-Gruppen geprüft; der unveränderte Core-Vertrag bleibt A2 mit rtc,originals. Danach werden ausschließlich Dokumente aktualisiert.

PRIDE ist diesmal per SSH zweimal im Timeout und per Ivy service_unavailable/not_executed. Deshalb kein neuer Mac-/iOS-Build oder -Lauf: Der gemeinsame Raumtest ist für Windows/macOS eingebunden, auf Mac noch ungebaut/unausgeführt. Der tatsächliche Apple-Hardwaredecoderbeleg bleibt398 und betrifft den direkten Codec, nicht diese Raumprüfung. Normale unsignierte App-/Paketartefakte bleiben397 mit separat belegter späterer cfg-Formatierung; kein neuer normaler Paketbuild399. Windows-/Android-Artefakte lokal erneut exakt, Apple-Artefakte zuletzt398 aus der Ferne geprüft.

Das ist kein neuer RTP-Medien-, Mischplattform-, physischer Geräte-/UI-/Ausgabe-/OS-Lifecycle- oder Originaltransfer-/Exportnachweis. Reale Apple-/Android-Laufzeit, iOS-Screen-Senden, WAN/TURN, UHD-/Dauerlast und Release/Archiv bleiben offen; gestrichene Web-Handy-/Wärmeprüfungen bleiben gestrichen. Nächster unabhängiger Implementierungspunkt ist iOS-Screen-Senden; den vorbereiteten gemeinsamen Raumtest auf PRIDE nachholen, sobald der Host wieder erreichbar ist. Gesamtauftrag Todo. Nachweise: work/task155-turn399-checkpoint.json, audit.json, fixture-finding.json, core-feature-finding.json, a2-tests.json und input-provenance.json mit demselben Präfix. Frühere Fehler, Artefakte, .env, Cargo.lock und Originale bleiben erhalten. Keine Anhänge, Installation, Veröffentlichung, Browser-/UI-/Sensor-/Audioausgabe- oder Originalspeicherstarts.

Die korrigierten iOS-Lifecycle-Fixtures verwenden weiterhin eine synthetische Session und injizierte Signale. Der neue Raumtest verwendet unter Windows den wirklichen Standarddecoder; daraus folgt kein iOS-/UIKit-/VideoToolbox-Gerätebeleg.

## Historischer Stand vor399

Stand14.11.2026, TASK-0155 /398. Der tatsächliche gemeinsame Apple-Empfangsdecoder besteht jetzt auf PRIDE (arm64, Mac-SDK27.2, Mindestziel12) die ausdrücklich optierte Hardwareprüfung. 32 gesicherte, ausschließlich erzeugte Edge-WebRTC-Zugriffseinheiten für Kamera und Screen werden in vier neu geöffneten Sessions insgesamt64-mal durch den unveränderten Produkt-Native-Adapter und gemeinsamen Codec dekodiert. Hardwareanforderung und typisierte SDK-Bestätigung bleiben zwingend. Alle64 tatsächlichen Callback-Verarbeitungstokens sind exakt zugeordnet und verbraucht; RTP-/Empfangszeit bleiben erhalten, eine nicht vorhandene RTCP-Senderzuordnung bleibt None.

48 echte NV12-Bilder werden nach schreibgeschütztem Lock in320×180-RGB-Vorschauen kopiert. CoreVideo meldet BT.709 Limited/sRGB; keine dieser Kopien ist diagnostisch grau. Kamera-Farbstichprobe185/52/115 gegenüber erzeugter Referenz187/51/119, Screen33/153/68 gegenüber34/153/68; größte geprüfte Abweichung vier Codewerte. Acht verdeckte und acht veraltete Bilder werden vor der Pixelkopie übersprungen.64 tatsächliche Rust-Bildbesitzer werden einmalig abgegeben; vier reale Registration-Destruktoren kehren nach Warten/Invalidieren/Freigeben zurück. Diese Besitzerzähler sind kein Audit sämtlicher interner SDK-Referenzen und keine physische Monitor-/Farbkalibrierung.

59 verschiedene Mac-Rustfälle bestehen: die neue ausdrücklich gestartete Hardwareprüfung,44 vorhandene Displayfälle (zwei Opt-ins im Gruppenlauf ignoriert) und14 vorhandene Lifecycle-Fälle. Tatsächliches Mac-Inventar1336; das Windows-Inventar1407 ist ein anderer Plattformumfang und wird nicht als identische Liste verglichen. Testbuild Exit0 mit25 nativen und einer Serverwarnung, neue Fixture ohne Warnung. SDK-ABI, aktuelle Compilerabhängigkeiten, Hardwareausgabe und Abschlüsse sind unabhängig geprüft. Alle402 vorher ausgewählten Testdateien bleiben bytegleich; nur ein bedingter Mac-Testmodulimport kommt zur vorhandenen Native-Datei hinzu. Produktionsfunktionskörper unverändert, keine Decoderkorrektur erforderlich.

Der erste Mac-Testbuild scheiterte an einer im übertragenen Manifest fehlenden vorhandenen Testhilfsdatei. A2 ergänzt75 vorhandene Rust-/Fixture-Dateien (716 breite Manifestpins), erhält den Fehlversuch und verwendet nur dessen Compiler-Cache erneut; keine alten Testkörper, Fristen oder Ignore-Regeln geändert.1149 ausgewählte aktuelle Quellenpins. Alle ausgeführten Produkt-/Testquellen bleiben nach dem erfolgreichen Build/Lauf exakt; Dokumente werden danach aktualisiert. Die vier normalen unsignierten App-/Paketbuilds bleiben die historischen397-A1-Artefakte mit separat belegter anschließender cfg-Formatierung.398 behauptet keinen neuen normalen Appbuild. Nur das lokale Testprogramm trägt die automatische Ad-hoc-Linkersignatur ohne Zertifikat/Konto.73 Text-/Metadatennachweise wurden lokal gesichert; das Mac-Testprogramm und App-Buildartefakte bleiben auf PRIDE, keine Anhänge.

Das ist tatsächliche Mac-VideoToolbox-Decodierung aus gespeicherten erzeugten Daten, keine neue Browseraufnahme, kein UI-/Sensor-/Audio-/Originalspeicherstart und kein iOS-Runtimebeleg. Reale Geräte-/Ausgabe-/UIKit-/Datei-/Routen-/Lifecycle-/Mischplattform-, iOS-Screen-Sende-, WAN/TURN-, UHD-/Dauerlast- und Release-/Archivabnahme bleiben offen. Nächster unabhängiger Schritt: den tatsächlichen Apple-Hardwaredecoder im Raum-Empfangsworker mit erzeugten H.264-Daten und Unterbrechung/Schließen/Wiederaufnahme prüfen. Web-Handy-/Wärmeprüfungen bleiben gemäß Nutzerentscheidung gestrichen. Gesamtauftrag Todo. Nachweise: work/task155-turn398-checkpoint.json, apple-audit-a2.json (maßgeblich), apple-original-index.json, test-preservation.json und input-provenance.json mit demselben Präfix. Ein früher Arbeitsaudit mit irrtümlich null gezählten JSON-Warnungen ist erhalten; der maßgebliche Audit zählt die tatsächlich auf stderr gerenderten26 Warnungen.

Der hier geprüfte Decoder wird von macOS und iOS gemeinsam kompiliert. Die tatsächliche Ausführung398 erfolgte ausschließlich auf macOS. iPhoneOS-Build397 und Simulator-SDK-Prüfung bleiben davon getrennt; aus dem Mac-Hardwarebeleg folgt keine iOS-Geräteabnahme.

## Historischer Stand vor398

The normal iOS backend now selects the shared macOS/iOS VideoToolbox decoder
for remote camera and screen video. Both room ports report receive availability.
The receiver opens no camera, microphone, capture permission or local original
archive. iOS screen publication remains a separate open feature.

The application minimum remains iOS17.0. Apple's hardware-required decoder
specification and using-hardware readback are available from17.0; the existing
encoder's separate17.4 hardware-key lookup is unchanged. The actual iPhoneOS and
simulator27.2 header fixtures pass at17.0, including CMTime, block, CoreMedia and
CoreVideo signatures and both hardware keys. The normal iPhoneOS and macOS397-A1
builds compile the shared receive native/FFI/codec sources with the strict
clashing-extern-declaration lint. SDK availability is not hardware runtime proof.

The unchanged receive contract requires a first IDR with one bounded SPS/PPS,
progressive8-bit4:2:0 Baseline and visible dimensions48px through1280×720.
Changed parameter sets and invalid AVC framing fail before native input. The
SDK format dimensions must agree, hardware decoding is mandatory and read back
as a typed boolean. No software fallback is silently selected.

One owner supplies exact processing CMTime tokens. The synchronous output block
retains its own immutable image and returned time values; it never borrows the
owner or UI. The existing timestamp association preserves RTP identity/age;
skipped or stale output advances decoding without RGB copying. NV12 video-range
geometry, bounded plane extents and read-only lock/unlock precede the existing
320×180 thumbnail conversion. All required supported color tags must be present;
missing/unsupported tags stay diagnostic. No color is inferred from media role
or dimensions. Native wait/invalidate and final CF release stay on the worker;
there is no promised deadline for blocking OS calls.

The existing UIKit scene monitor publishes interruption state. The room actor
closes playback and receive owners before releasing identity. Two new portable
tests exercise actual common actor/store/coordinator/lease and the shared Codec
with a scripted Session, for camera and screen separately. Decoder destruction
is held; lease/control binding survive until its real thread join. Quick
Suspend/Resume cannot reopen automatically; the retired source is rejected;
an acknowledged Resume reopens the same stored room and participant. No capture,
audio output, UIKit delivery or VideoToolbox decoding is performed by these tests.
All50 display and15 system lifecycle cases pass, four old opt-ins remain ignored;
the1407-name inventory preserves1405 existing names. Old test bodies and bounds
are unchanged, with one cfg(test) module import added.

The CoreVideo-only fixture from396 now runs on PRIDE:441 tag combinations with
four supported/437 diagnostic outcomes,441 independent-neighbor checks and nine
metadata transitions.2496 copied attachment references are each released once.
It compiles the exact Color/Transfer, Retained and complete color-reader source
fragments and uses actual CF/CoreVideo synthetic buffers. Counts and fragment
hashes match the Windows API model. It does not execute the decoder, pixel-layout
reader, Slint image output or physical device. The first unsigned ARM64 fixture
was SIGKILLed before a result. The corrected driver keeps the linker's automatic
local ad-hoc page hashes for this test executable and verifies adhoc/linker-signed
flags with no team identity. No certificate/account is used. Both normal Apple
application artifacts are independently confirmed unsigned.

Run SDK fixtures on an existing Mac/Xcode with:

`sh scripts/native-ios-video-decoder-check.sh`

This checks both SDKs and starts no application or device. The standalone color
driver remains `node scripts/native-macos-receive-color.mjs <fresh-config>`;
see its pinned397-A2 configuration and docs/macos-video-decoder.md. Every run
uses a fresh root. Remote snapshots use explicit env:null; .env is never copied.

Normal397-A1 artifacts: Windows5 warnings, Android19 Rust/3 Java options,
macOS26 and iPhoneOS71. Both Apple SDK27.2 builds, Mac minimum12 and iOS17,
have default features and dev-debug0. Complete iPhoneOS Xcode package and
actual Cargo/worker closes pass; its single ARM64 FAT-container slice matches
the thin Cargo program byte for byte. The simulator package was not rebuilt;
its last evidence remains371. No app/device/sensor start, installation,
distribution signing, publication or artifact transfer is part of this result.

Build/unit sources are A1 and functional tests A2. The final A3 Rust difference
only formats one cfg attribute; exact replacement proves identical tokens and
function bodies, and rustfmt passes. Build/test provenance stays pinned before
that whitespace change; diagnostic source line numbers may differ. Current
sources and actual build sources are deliberately recorded separately.

Next: actual shared VideoToolbox decoding of preserved generated H.264 units,
returned processing times, pixel values, skipped output and owner cleanup.
Actual iOS hardware/UIImage/Slint output, UIKit lifecycle, device routes/files,
mixed sessions, WAN/TURN, UHD/sustained load and Release/archive remain open.
Source implementation plus a build is not physical iOS acceptance. Root task
stays Todo; the user's waived Web phone/thermal checks stay waived.

Evidence: work/task155-turn397-checkpoint.json, review.json,
apple-original-index.json, post-format-verified.json and four normal build audits.
Older original/transfer/export proofs are retained and were not rerun397.

- [Required decoder hardware](https://developer.apple.com/documentation/videotoolbox/kvtvideodecoderspecification_requirehardwareacceleratedvideodecoder)
- [Using-hardware readback](https://developer.apple.com/documentation/videotoolbox/kvtdecompressionpropertykey_usinghardwareacceleratedvideodecoder)
- [Synchronous output handler contract](https://developer.apple.com/documentation/videotoolbox/vtdecompressionsessiondecodeframe(_:samplebuffer:flags:infoflagsout:outputhandler:))
- [Apple Silicon executable and automatic local linker signatures](https://developer.apple.com/documentation/macos-release-notes/macos-big-sur-11_0_1-universal-apps-release-notes)
