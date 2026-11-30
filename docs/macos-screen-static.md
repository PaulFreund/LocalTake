# Private Mac screen: bounded static presentation

TASK-0155 continuation236. Builds on [original source](macos-screen-original-source.md) and [writer](macos-screen-writer.md). This page supersedes their one-second static-gap limitation. Normal Mac recording/UI remains gated pending actual platform acceptance.

## Behavior

The same original source worker retains one qualified immutable OriginalCopy and shares it using Arc. The existing condition variable gains static presentation deadlines, at most twice per second with100 ms lookahead. No new capture, thread, SDK call or live-frame fallback is added. A held picture displays the last known content. It does not assert that the physical display stayed unchanged or that the SDK captured new pixels.

The first presentation begins at the qualified acquisition timestamp. Subsequent held presentations use the same allocation and raw acquisition facts, with at most500 ms duration each. A new qualified acquisition retains its actual next ordinal and begins at its own timestamp. Both producer and mux check exact continuity and identity. A new acquisition behind an already emitted interval fails partial rather than being discarded or rewriting history.

The shared encoder Timeline still limits a sample to one second; no global duration guard is relaxed. All acquisition timestamps, clock relations, local nanosecond bounds, optional display_time, SDK duration, ordinal, profile, consent and source color remain exact. SEI v2 contains189 payload bytes: all188previous bytes retain their offsets, version becomes2, and a final byte marks captured0 or held1. Track metadata explicitly declares this presentation and provenance version. The raw SDK duration never becomes a fabricated acquisition/hold duration.

The private original codec requests IDR at the first presentation and at two-second boundaries. Actual AVC must contain an IDR when requested or the codec fails. Camera and live Screen paths keep their previous false-request behavior; actual SDK calls, Timeline arithmetic and SPS checks are unchanged. The existing store seals ordinary keyframe segments.

## Bounds and completion

The existing16 descriptor/16 MiB raw queue conservatively charges a full payload for each Arc reference, even when held pictures share an allocation. The original worker owns at most one pending acquisition; writer/mux remember a Weak identity. Encoded storage retains its existing120 picture/16 MiB limits. A late owner can cause bounded catch-up pressure and partial recording; no unbounded backlog, blocking callback or silent quality reduction is introduced.

An authentic stop limits every presentation. The final remainder is emitted only after actual SDK retirement. The existing actual source TLS/OS join still precedes source_done and writer Stop; actual video/store outcomes and the multi-track owner remain necessary before Archive.finish. A source-stage success does not certify the whole recording. Loss, abort, failed SDK retirement, unknown join, a backdated stop before already emitted content or a late image never become Saved. The main owner must continue Source.progress through stop and retirement.

## Verification

373 selected Rust cases passed:284 screen,66 encoder,23 worker;10 new plus363 prior. One existing manual WindowsAVCreplay remains ignored without an explicitly configured own replay input; no new case ignored.904 unit cases inventoried, not a full-suite run.

Five new source tests exercise a4.6 s static picture with periodic output, IDR segments and hash-identical reopen, real-image replacement, loss after held prefix, backdated stop and delayed actual SDK retirement. Four new ingress/writer tests verify versioned raw SEI facts, exact same-allocation holds, rejection of equal-but-new copies, first-held/rewind/gap/over500ms rejection and prohibition of resuming an old image after another acquisition. A codec test ignores an IDR request and proves real-bitstream rejection/latching. The earlier one-second failure test now expects four bounded presentations and Saved; raw-fact assertions update only version/length/appended-kind expectations. All other source test bodies remain exact.

4 Cargo commands;0 failed;0 compiler failures;0 failed completed cases. Final a1:whole wrapper and all four Cargo commands0. Actual compiler-artifact binaries retained;normal Windows fresh/reuse recorded,notrun. No hung case or processstop. One initial implementation patch rejected before application (duplicate Delete/Add target);all before hashes verified unchanged,then corrected Update. Five local discovery/read failures corrected with guarded/scoped/exact paths. All prior235failed/superseded stands and post-comment property-order assertion incident retained separately. One closeout helper assertion selected a Session trait declaration instead of the actual Codec method. Failed helper and record retained, exact implementation marker corrected; existing diff logs revalidated, no source or Cargo repetition.

Windows normal build succeeds; actual output is retained locally and not launched. Android is not rebuilt because changed compiled paths are private Mac/test modules; previous actual ARM output is preserved. Warning headings:screen-tests:12, codec-tests:12, worker-tests:12, normal-build:3.868 inputs frozen before each Cargo attempt;8 earlier sources changed,2 new,858 earlier exact. Whole Cargo.lock, protected files, user media/profiles and all earlier failed/superseded/current source/binary evidence are retained.

The SDK/clock/pixel/SPS fixtures are synthetic; structural VCL does not prove decoding or actual media. Actual Rust ownership, threads/joins, container/store and archive hashes are exercised. Actual Apple Rust/SDK/ABI/link/MainThread/Picker/SCK/VT/SPS/decode/color/transport/load acceptance remains unavailable. Questions261/264, real folder regrant/Pixel thermal, iOS and mixed/full parity remain open. Overall task remains Todo. No attachments.

## Next work

Den privaten Mac-Originalmodus mit dem vorhandenen Raum-/Mehrspur-/Take-Besitzer und expliziter Picker-/Originalfreigabe verbinden. Zuerst aktuelle Aufnahme-, MainThread-, Quellenwahl- und geordnete Mac-Kamera-Beobachterverträge lesen. Dieselbe vorbereitete Capture und qualifizierte Originalquelle für einen begrenzten Live-Beobachter verwenden; keinen zweiten Capture-Lebenszyklus, keine Umdeutung verlustbehafteter Liveframes und keine heimliche Qualitätsänderung. Authentische Start-/Stoppläne, laufende Main-Bedienung, tatsächliches Source-Ende/OS-Join und Video-/Speicher-Outcome vor Archive.finish zusammenführen. Neuer v2-Vertrag unterscheidet erfasste und gehaltene Präsentationen; alle Raw-Werte/Originalordinale bleiben erhalten. Hold-Überlast, verspätetes Bild hinter schon dargestelltem Ende und zurückdatierter Stop bleiben Teilbestand; kein Trimmen oder stilles Verwerfen. Normale Mac-UI bis tatsächlicher Abnahme gesperrt halten. Antworten #261/#264 vorziehen; bei bereitgestelltem Mac zuerst sh scripts/native-macos-devices-check.sh und reale SDK-/ABI-/Rust-/Linkfehler zuerst beheben.

Evidence: work/task155-macos-screen-static-{verification,build-results,final-rehash,next-work}.json and source-snapshot-a1.json.
