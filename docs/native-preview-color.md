# Native receive color and Apple backend /397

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

## Historischer Stand396

# Native receive color evidence

Stand 13.11.2026, TASK-0155 /396. Der unveränderte macOS-Empfangsmetadatenleser besteht eine isolierte Rust-Vertragsprüfung auf ENVY. Der neue Treiber kompiliert die exakt gehashten Produktquellfragmente für Color/Transfer, Retained und color gegen ausdrücklich synthetische CF-/CoreVideo-Rückgaben. Von441 Attributkombinationen sind vier bekannt (709-Primärfarben,709/sRGB-Transfer,709/601-Matrix);437 bleiben unbekannt.441 zusätzliche Prüfungen eines zweiten Puffers und neun Wechsel bekannt → fehlend/ungeeignet → bekannt verhindern einen stillen Rückgriff auf Nachbar-/Vorwerte.2673 Attributanfragen ergeben2496 kopierte und2496 freigegebene Referenzen, keine offene Referenz. Das ist ein Metadaten-/Besitzvertrag; keine neue Bild-/Farbmessung, OS-Dekodierung oder normale Anwendungsausführung.

Zwei ausschließlich in work geänderte Quellkopien werden erkannt: erfundene Farbe bei fehlenden Angaben und ausgelassene CF-Freigaben. Beide kompilieren und scheitern wie vorgesehen an der Runtimeprüfung. Der Treiber enthält außerdem einen getrennten echten CoreVideo-Backendpfad mit zwei erzeugten64×64-420v-Puffern und eine Apple-Headerprüfung. PRIDE ist aktuell per SSH nicht erreichbar und Ivy meldet service_unavailable/not_executed. Deshalb sind diese Apple-SDK-/ABI-/CoreVideo-Läufe offen. Nur der unveränderte Rust-Backendkörper wurde zusätzlich auf Windows ohne Framework-Linkattribute und ohne Linken typgeprüft; das ersetzt keinen Apple-Targetbuild. Der Treiber unterstützt ausdrücklich env:null, sodass .env für eine spätere Mac-Prüfung nicht übertragen werden muss; die ENVY-Datei ist separat bytegleich geprüft.

48 bestehende Displaytests bestehen erneut, vier optierende Tests bleiben ignoriert. Verwendet wird das unveränderte, erneut gehashte Unit-Artefakt395; alle ausführbaren Eingaben sind exakt. Kein neuer Anwendungs-/Paketbuild, kein neuer Unit-Testname: Inventar1405 unverändert. Alle394 bisherigen Testdateien und alle630 Dateien des breiten Nativmanifests bleiben bytegleich. Normale Windows393-/Android388-Artefakte und ihre tatsächlichen Produktionseingaben bleiben exakt; neue Prüfhilfen fehlen in ihren Compilerabhängigkeiten. Die drei vollständigen Mac-Dateien für Empfangsleser/FFI/CF-Owner stimmen mit dem historischen normalen Macbuild377 überein; daraus folgt kein aktueller vollständiger Macbuild. A2/A3 bestehen ohne Warnungen mit identischen Produktfragmenten und Ergebnisdaten. A1 wurde vor Runtime wegen zweier im schmalen Fixture unbenutzter Vollbereichsvarianten durch -Dwarnings abgewiesen; A2 prüft diese Alternativen explizit, ohne Warnungen zu unterdrücken. Gesicherte Vorprüfungsannahmen wurden nur in neuen work-Prüfskripten korrigiert, alte Tests unverändert. Der abschließende Displaylauf fand nach Ende aller Compiler statt.

Gesamtauftrag weiter Todo. Nächster unabhängiger Implementierungspunkt: iOS-Videoempfang. apps/native/src/video_display.rs schließt iOS derzeit aus Modul-/Backend- und Kamera-/Screen-Empfangsverfügbarkeit aus; der Backendpfad meldet dort nicht verfügbar. Gemeinsamen Apple-Empfangsadapter und iOS-Grenzen untersuchen, tatsächlichen Apple-Build separat nachholen. Reale Geräte-/Ausgabe-/Lifecycle-/Mischplattform-, WAN/TURN-, UHD-/Dauerlast- und Release-/Archivabnahme bleiben offen. Die gestrichenen Web-Handy-/Wärmetests bleiben gestrichen. Frühere RTC-/Original-/Transfer-/Exportnachweise wurden396 nicht wiederholt. Belege: work/task155-turn396-color-audit.json, review.json, negative-controls.json, mac-body-typecheck.json und checkpoint.json mit demselben Präfix.1143 geprüfte Quellenpins,1144 aktuelle nach Dokumentergänzung. .env, Cargo.lock, Originale und alte Artefakte erhalten. Keine Sensoren, UI, Installation, Signierung, Veröffentlichung oder Anhänge. Details und Prüfhilfe: docs/macos-video-decoder.md.

## Historischer Stand395

Stand 13.11.2026, TASK-0155 /395. Android's existing strict output-color contract is now checked separately through actual SDK constants, unchanged product Java with synthetic Android APIs and actual Rust color/planes/Codec with a scripted Session. Complete BT.709 standard/range/SDR transfer is colored; missing/unsupported tags stay diagnostic, wrong types fail closed with Image/buffer cleanup. Three known and nine diagnostic records, independent floating-point pixel reference, delayed/reordered tokens, skipped copies, exact release and a failing global-format mutant are verified. No Android runtime/JNI/hardware decoder or physical color evidence. No production change or Android equivalent of Windows' SPS missing-transfer recovery is introduced. See docs/android-video-decoder.md and work/task155-turn395-color-audit.json; Windows393/394 evidence below remains historical and valid within its recorded scope.

## Historischer Stand394

Stand 13.11.2026, TASK-0155 /394. Der Windows-Farbempfang393 besteht jetzt kontrollierte SPS-Wechsel im selben tatsächlichen Microsoft-H.264-Decoderlebenszyklus: bestätigt → fehlendes Videosignal → bestätigt → fehlende Farbbeschreibung → bestätigt → HDR-Transfer → bestätigt → fremde Primärfarben → bestätigt. Je neun Phasen mit16 Bildern in zwei Decoderinstanzen, insgesamt288 angenommene Eingaben.217 tatsächlich zurückgegebene Bilder sind anhand ihres Ausgabetokens, ihrer Farbe beziehungsweise Diagnose und Pixelwerte geprüft. Im normalen Produktionsdecoder144 Eingaben/108 Bilder und36 Aufrufe ohne Darstellung; im verzögerten Fall109 Bilder sowie35 vollständig verbrauchte Ausgaben in sieben normalen drain(false)-Stapeln.

Die verzögerten Stapel halten höchstens fünf angenommene OS-Eingaben vor ProcessOutput für20ms zurück.14 zurückgegebene Bilder gehören zu anderen Farbmetadaten als den inzwischen aktuellen Eingaben: fünf ältere bekannte Bilder bleiben farbig, neun ältere unbekannte bleiben diagnostisch grau. Die tatsächlichen per-output Produktionsbausteine für Format, Zeitzuordnung, Farbauflösung und Pixel werden einzeln beobachtet; der normale Skip-Pfad wird direkt ausgeführt. Alle Zeit-/Farbzuordnungen sind abschließend verbraucht. Ein tatsächlicher MF_E_NOTACCEPTING-Rückstau wurde in diesem begrenzten Lauf nicht beobachtet und wird nicht als geprüft behauptet. Microsoft beschreibt den [ProcessInput-/ProcessOutput-Vertrag](https://learn.microsoft.com/en-us/windows/win32/api/mftransform/nf-mftransform-imftransform-processinput); daraus wird keine konkrete Warteschlangenkapazität dieses Decoders abgeleitet.

Die erzeugten Edge-WebRTC-Daten aus393 werden lokal wiedergegeben. Nur die neue Prüfhilfe variiert SPS-Farbfelder und eindeutige Testzeitstempel; sämtliche Bildnutzdaten und PPS bleiben exakt. Die Produktion schreibt weiterhin kein SPS/RTP um. Das ist ein kontrollierter tatsächlicher OS-Decodernachweis, kein neuer RTC-, Encoder-, Geräte- oder physischer Farbwechsel. Tatsächliche OS-Attribute ändern sich mit: fehlendes Videosignal ergibt hier Bereich2, HDR Transfer15, fremde Primärfarben9. Ungeeignete Quellen bleiben diagnostisch; bestätigte Farben kehren mit Pixelabweichung höchstens8 gegenüber der erzeugten Quelle zurück. Keine Farbmetadaten aus Auflösung, Medienrolle oder Pixeln erfunden.

| Plattform | Letzter tatsächlicher normaler Build | Aktueller Nachweis und offene Abnahme |
| --- | --- | --- |
| Windows x64 | Debug393-A2, fünf Warnungen, Standardfeatures; bytegleich |394 Farbwechsel mit verzögerten/übersprungenen tatsächlichen OS-Ausgaben. Reale Sensoren/Ausgabe, WAN/TURN, UHD-/Dauerlast, Release/Archiv bleiben offen |
| Android ARM64 | Unsignierte normale APK388-A4,19 Rust-/drei Java-Optionswarnungen; bytegleich | Frühere normale/synthetische Medienpfade behalten ihre Herkunft. Als Nächstes eigenen Eingangsfarbpfad prüfen; tatsächliche MediaCodec-/Projektions-/Geräteabnahme offen |
| macOS arm64 | Debug377,26 Warnungen; SDK27.2/min12 | Älterer normaler Build; aktuelle Geräte-/Farb-/Lifecycle-/Mischsitzungsabnahme offen |
| iOS arm64 | Unsigniertes iPhoneOS378,75 Rust-Warnungen; SDK27.2/min17, Simulator371 separat | Älterer normaler Build; aktuelle Geräte-/Farb-/Routen-/Datei-/Lifecycle-/Mischsitzungsabnahme offen |

48 Displaytests bestehen, drei ausdrücklich optierende Tests bleiben im Gruppenlauf ignoriert. Der neue Farbwechseltest besteht separat. Inventar1404 erhält alle1403 bisherigen Namen.386 alte Testdateien bleiben bis auf einen Modulimport bytegleich; alte Testkörper, Fristen und Ignore-Regeln sind exakt. Alle630 nativen Produktionseingaben sowie normale Windows393-/Android388-Artefakte bleiben bytegleich; normale Compilerabhängigkeiten schließen die neuen/geänderten Tests aus. Kein neuer normaler Paketbuild nötig. Testbuilds A2/A3/A4/A5 erfolgreich mit je13 Warnungen. Zwei frühe neue Prüfhilfen scheiterten an vorausgesetztem Rückstau nach einer beziehungsweise innerhalb von acht zurückgehaltenen Eingaben. A5 prüft die tatsächlichen kleinen Ausgabestapel ohne diese Annahme; Fehler, Quellen und separat abgeschlossene Normalserie sind gesichert. Die ursprüngliche PowerShell5-Buildhülle und eine vor Teststart korrigierte Stagingpfadangabe sind ebenfalls dokumentiert.

Gesamtauftrag weiter Todo. Nächster unabhängiger Schritt: Android-Empfangsfarbattribute und konservatives Rückfallverhalten anhand vorhandener SDK-/Adapterpfade prüfen; Gerätebefunde offenlassen. RTC-/Original-/Transfer-/Exportprüfungen393/392/391 sind frühere Nachweise und wurden394 nicht wiederholt. Gestrichene Web-Handy-/Wärmetests bleiben gestrichen. Nachweise: work/task155-turn394-transition-audit.json, work/task155-turn394-review.json und work/task155-turn394-checkpoint.json;1129 Quellenpins. .env, Cargo.lock, Originale und bisherige Artefakte erhalten. Keine Sensoren, physische Ausgabe, neuen Browserprofile, Apple-Aktionen, Installation, Signierung, Veröffentlichung oder Anhänge.

## Historischer Stand393

Stand 13.11.2026, TASK-0155 /393. Der Windows-H.264-Empfang kann eine tatsächlich ausgelassene Transferangabe aus dem expliziten SPS des jeweiligen angenommenen Eingabebildes übernehmen. Der gemeinsame Capture-Metadatenleser bleibt unverändert streng. Die Änderung sitzt ausschließlich in video_display_windows.rs und video_display_windows_color.rs.

In zwei tatsächlich erzeugten Edge157.0.4341.46-WebRTC-Streams trägt das unveränderte Baseline-SPS CICP primaries=1, transfer=13, matrix=1 und full_range=true. Der normale Microsoft-Softwaredecoder liefert NV12 mit MF-Primärfarben2 (BT.709), Matrix1 (BT.709), Bereich1 (voll), aber ohne Transferattribut. Deshalb zeigte die alte strikte Vorschau die Luma85 beziehungsweise122. Der neue Adapter ergänzt allein die fehlende Transferfunktion sRGB aus diesem bestätigten SPS und verlangt passende OS-Primärfarben, Matrix und Bereich. Der Decoder-Medientyp selbst wird nicht überschrieben. Microsoft beschreibt die getrennten [Farbattribute](https://learn.microsoft.com/en-us/windows/win32/medfound/extended-color-information) und den [H.264-MFT samt Formatwechsel](https://learn.microsoft.com/en-us/windows/win32/medfound/h-264-video-decoder). Die beobachtete Auslassung ist ein Messbefund dieses Hosts, keine aus der Dokumentation abgeleitete allgemeine Windowsgarantie.

Unbekannte oder unvollständige Quelle, nicht unterstützte Primärfarben/Transferwerte einschließlich HDR, vorhandenes unbekanntes Transferattribut, falscher Attributtyp und unpassende Matrix/Bereich erhalten die Diagnose. Eine vollständig bekannte OS-Ausgabefarbe bleibt maßgeblich. Der begrenzte Metadatenleser bestätigt zunächst die vorhandene progressive Baseline-Geometrie und liest nur durch die VUI-Farbfelder; er ersetzt keinen vollständigen H.264-Validator. SPS höchstens4096 Bytes, höchstens16 angenommene wartende Farbzuordnungen. Erst nach erfolgreichem ProcessInput wird ein Farbwert an den getrennten Verarbeitungstoken gebunden; ProcessOutput verbraucht anhand seines tatsächlich zurückgegebenen Tokens den passenden Wert auch für verworfene Bilder. Die bestehende 320×180-/5fps-Vorschau, Originalbytes, Encoder und Zeitbasis bleiben erhalten.

Die [WebRTC-Farberweiterung](https://webrtc.googlesource.com/src/+/main/docs/native-code/rtp-hdrext/color-space/README.md) bietet einen weiteren Metadatenweg. Die isolierten Browserangebote und -antworten enthalten diese Erweiterung. Diese Windowskorrektur benötigt sie nicht: Der tatsächliche SPS enthält hier bereits alle benötigten Angaben. Die Tests ersetzen oder erfinden keine Farbmetadaten und schreiben weder SPS noch RTP um.

Vorher/Nachher verwendet exakt denselben gespeicherten WebRTC-Datenbestand:32 angenommene und tatsächlich dekodierte Bilder, gleiche SPS-Bytes, RTP-Zeitzuordnungen und MFT-Ausgabeattribute. Kamera85/85/85 wird186/52/118, Screen122/122/122 wird34/154/66. Die Werte stimmen mit der unabhängigen Browserdekodierung überein. Zusätzlich frische32 WebRTC-Bilder und acht native Farbbeobachtungen im normalen Vierermesh einschließlich selektivem Neuaufbau und Teilnehmerwechsel.48 Displaytests plus die separat optierten Decoder-/Meshläufe bestehen; fünf neue Regressionstests prüfen Tag-Lücken/Konflikte, HDR, Datentypen, Metadatenpräfixe sowie akzeptierte/verspätete/übersprungene Tokens und die16er-Grenze. Normale Windows393-Ausgabe gebaut; kein physischer Monitor-/Sensor-/ICC-Nachweis. Tatsächliche SPS-Farbwechsel unter verzögerten OS-Ausgaben bleiben die nächste Prüfung. Nachweise: work/task155-turn393-color-audit.json und work/task155-turn393-checkpoint.json.

## Historischer Stand123

Native thumbnails now produce sRGB RGB code values from explicitly described
SDR input. The source observer carries the YUV matrix, nominal range and RGB
transfer separately. Known colors require BT.709/sRGB primaries and D65; other
primaries, HDR and incomplete metadata produce the existing luma-only diagnostic
with an explicit missing-or-unsupported-color note. Original NV12, encoders,
dimensions, timestamps, queues and the 320x180 / 5fps preview limit are unchanged.

Matrix and range alone do not identify a color space. See Microsoft's
[extended color information](https://learn.microsoft.com/en-us/windows/win32/medfound/extended-color-information),
[transfer enumeration](https://learn.microsoft.com/en-us/windows/win32/api/mfobjects/ne-mfobjects-mfvideotransferfunction)
and [primary enumeration](https://learn.microsoft.com/en-us/windows/win32/api/mfobjects/ne-mfobjects-mfvideoprimaries).
Windows capture and decoded-video display share one explicit metadata reader.
It admits either supported matrix (601 or 709), limited/full range, explicit
709/sRGB primaries and explicit 709 or sRGB transfer. A 601 **matrix** does not
imply 601 **primaries**. Actual 525/625 primaries are not converted by this path.
Missing attributes are not filled from dimensions or suggested OS defaults.
Devices/decoders previously given approximate color from matrix/range alone may
now show the labeled monochrome diagnostic. This does not alter stored video.

The thumbnail reconstructs nonlinear RGB with Q16 matrix coefficients, clips to
supported SDR gamut, applies inverse BT.709 to linear light, then the sRGB OETF.
Already-sRGB input skips the curve conversion. The piecewise curves and common
primaries are defined in [AOSP Dataspace](https://android.googlesource.com/platform/hardware/interfaces/+/main/graphics/common/aidl/android/hardware/graphics/common/Dataspace.aidl).
One immutable 4097-byte lookup is initialized once per process; each thumbnail
uses only integer matrix work and lookup, with no per-pixel powers or additional
full-resolution RGB buffer. Nearest spatial sampling uses the existing shared
NV12 2x2 chroma pair. This is bounded thumbnail reconstruction, not a new chroma
resampler, tone mapper or mastering-display/BT.1886 transform.

The default Android camera JFIF adapter already converts to explicit limited
BT.709. The new observer contract carries its BT.709 transfer through to this
display conversion. It therefore reverses the transfer change for the thumbnail
instead of treating BT.709 nonlinear RGB as sRGB. Full-range neutral BT.709 code
128 becomes sRGB 140; already-sRGB and unknown diagnostic luma stay 128.

The event-loop bridge still uses Slint `Image::from_rgb8` with `Rgb8Pixel`.
The pinned [Slint 1.18.1 software renderer](https://github.com/slint-ui/slint/blob/v1.18.1/internal/renderers/software/draw_functions.rs)
copies opaque RGB texture channels into target pixels. We supply sRGB-encoded
values; the untagged image does not establish ICC color management, compositor
behavior or physical monitor calibration. No rendered Slint/device-color or
physical camera acceptance follows from byte-level tests.

Verification uses an independent normalized double-precision matrix and curves,
not the production fixed coefficients or lookup. It covers 64000 uniform tuples
over both matrices, ranges and transfers, spatially varying frames in three
aspect ratios, all 256 neutral values, clipping, endpoints and monotonicity.
Maximum allowed channel error is 0.65 of an 8-bit code against the unrounded
reference. Every input remains byte-identical. A separate composed test checks
all 256 camera-JFIF gray values through the actual portable camera color route
and actual thumbnail, allowing two codes for the intermediate 8-bit YUV rounding.
The previously established C-vs-Rust kernel equality remains pinned evidence;
this turn does not repeat JNI/Camera2 runtime qualification.

The real Windows encoder/decoder test separately validates decoded image timing
and gray markers against either explicitly known BT.709 limited-to-sRGB output
or the labeled diagnostic luma. Color admission tests reject missing/unknown
transfer/primaries, PQ, HLG, unsupported gamma/primaries, matrix and range.
Android public capture remains disabled pending orientation/dimension and actual
Camera2/clock/throughput/lifecycle acceptance.

Turn123 results on 2026-11-07: 211 current Rust client tests pass, one existing
test ignored. The 64000 uniform tuples have maximum channel error 0.547349328;
1479264 spatial channel comparisons meet the same 0.65-code limit. The composed
256-gray camera roundtrip has maximum error two codes. Initial 210-test success
preceded the additional composed gray test and updated diagnostic wording.
The complete current suite and focused numerical measurements are retained in
`work/task155-preview-transfer-rust-final.log` and the two metrics logs.
