# macOS Screen: join publication and capture test scheduling

TASK-0155 continuation243, ENVY, 2026-11-10. The overall ticket remains Todo. The normal Mac UI remains gated; this is a private macOS-path repair validated through Windows synthetic SDK/codec fixtures.

## Published completion precedes Main retirement

Main previously called source.progress(), published its result to the room channel, published live progress, then called status() again. A source or live join could finish between publication and the last read. Main could therefore return Ended and be removed by the controller while a channel still held Closing. The recorder's source/live close future then waited for a publication whose Main owner had already gone away. Actual joins and a released SDK alone did not resolve that stale channel.

Main now combines the exact source/live snapshots it has published. A completion arriving afterward retains Main for the next tick. The controller may show a newer status in its view, but the owner remains busy and serviced until its terminal channel snapshots have actually been published. Source, live error/Retained results, real joins, retirement, identity and archive barriers remain required. No timeout, forced completion or background thread was added.

The new regression holds the existing actual source joiner's publication hook. A one-shot test hook releases that join only after Main has published Closing, waits for the actual joined flag, and returns to Main. Before the repair, the retained A6 executable deterministically removes the owner and fails the owner-present assertion. With the repair, Main stays present until the following publication, the real recorder finishes Saved, and channel closure follows. Only the injected interleaving is synthetic; the source thread, OS join, writer, store and archive completion remain real. One new unit case; every previous unit name remains present.

## Deliberate callback scheduling in positive fixtures

The A7 product repair passed all476 selected cases with two runner threads, then targeted repetition12 reproduced the earlier positive static-original failure. The admission trace established mutex-busy, ordered=true, dropped=0, followed by terminal Loss. It was not an exhausted pixel queue. The direct callback collided with reader/recycle bookkeeping on the same pool.

In test builds only, the positive fake SDK takes a per-pool callback gate also used for reader/dequeue and Frame recycling. The gate covers that tiny Rust bookkeeping and the explicitly successful fake acquisition; codec, observer, SDK lifecycle, writer, store and join work retain their concurrency. Pools and cases remain independent. The productive fill_timed/try_lock path still runs, and its result is still unwrapped/asserted. No loss is cleared, retried, suppressed or converted to a Saved result.

Direct pressure fixtures do not acquire the synthetic callback gate. Existing callback_lock_pressure_is_terminal_without_waiting_for_pool_lock still holds the actual state mutex on one thread and requires the callback on another to return Loss before that mutex is released. FIFO capacity, accepted-prefix draining, skip, ordinal loss, poison, abandoned payloads and partial archive cases remain unchanged and pass. The gate and its field do not exist in normal builds. A real native callback encountering pressure still fails its original conservatively; no new promise of loss-free hardware capture is made.

## Codec-error fixture bounds

The prior codec-error fixture sent a whole nominal one-second capture as a single frame. A probe linked against the actual frozen Core dependencies enumerated100000 synthetic room-clock windows. Separately rounding their endpoints produced1840 spans of1000001us, beyond the unchanged1000000us frame admission maximum. Its first example rounded1000.0084999999999ms/2000.0085ms to1000008us/2000009us.

The codec-error case now requests a750ms authentic window through the existing shared plans helper and asserts its one-frame duration fits the same bound. The default plans helper still requests1000ms for all its old callers. The test still preserves exactly one encoded prefix and requires Partial for both encode and complete faults. No product clock mapping, duration limit or assertion was weakened. The exact Input subbranch of the earlier A1 failure was not captured; the probe independently demonstrates the fixture defect. A separate100000-iteration std::Instant bracket probe found no quantization mismatch, so that hypothesis was not used as a repair.

## Validation and retained attempts

Final A8:476 selected cases pass with two test threads and two build jobs:347 Screen,66 encoder,23 worker,32 media,8 choices. Eight existing manual cases remain ignored. The inventory contains967 cases, including all966 prior names; this is not a full-suite run. The same retained final executable also passes two additional347-case Screen runs and20 repetitions of six targeted cases. These are three full selected Screen runs and120 targeted executions of the final source. Direct lock-pressure and queue-loss cases pass with their original strict expectations.

There are881 frozen source/build inputs:9 changed,872 exact, no new source file or dependency. Of89 existing tests in the changed files,85 bodies are byte-equivalent; the other four retain every previous assertion. Two only redirect the same wait through a diagnostic helper, one adds failure-state diagnostics, and the codec-error case selects the bounded window and adds a duration assertion. The two process joiner files were restored byte-exact after temporary diagnostic traces. The only product behavior change is Main's completion/publication ordering; the remaining changes are test hooks, scheduling and failure diagnostics.

| Attempt | Result                                                                                                                         |
| ------- | ------------------------------------------------------------------------------------------------------------------------------ |
| A1      | 345 Screen pass,1 old codec-error case fails Input; actual unit retained.                                                      |
| A2      | 345 pass,1 old disconnect/codec-destructor wait fails; exact caller captured.                                                  |
| A3      | 345 pass,1 old saved-original/live-release wait fails; source join traces retained.                                            |
| A4      | Test helper compiler E0599: thread Builder spawn Result was not unwrapped. No unit built.                                      |
| A5      | Corrected diagnostic helper;346 old Screen cases pass.                                                                         |
| A6      | New deterministic publication regression fails against old product code,0 pass/1 fail.                                         |
| A7      | Main repaired and codec fixture bounded;476 selected pass. Target repetition12 then exposes the separate pool mutex collision. |
| A8      | Positive callback schedule coordinated; final validation above passes.                                                         |

Earlier direct diagnostics are retained: A1 four-case runs fail on repetition3; A2 four-case runs pass5 times, then another series fails on repetition18 in the old identity-release case. A hundred separate codec-case runs pass. These results do not erase their whole-group failures. In total18 Cargo commands were issued:13 succeeded and5 failed, including the one corrected compiler failure and the expected old-code regression failure. Seven failed runtime case occurrences include direct diagnostics; one is the deliberate A6 regression. No process was forcefully stopped. All frozen attempts, actual failed/superseded/final executables and logs are preserved.

Six read/discovery path mistakes, one atomically rejected helper patch, the A4 compiler error and one direct-rustc clock-probe link error are recorded locally. The probe initially omitted Cargo's existing native library search paths; reusing the recorded build-script linked_paths fixed it without an SDK/dependency install. Existing compiler warning headings remain unchanged. The baseline's original-byte scan completed before its late three before-N.rs copies reflected our initial diagnostics; the verified prior242 frozen inputs are the authoritative original source, and both sets remain preserved.

The normal Windows client builds and is not launched. The prior actual ARM64 library is retained/hashed without rebuilding: the product change is confined to the private macOS path. No actual Mac SDK, ABI, link, decoder, device, physical Pixel, folder dialog or Web/native session acceptance is established here. The SDK, picker, pixels and structural AVC fixtures remain synthetic.

## Next work and access

Use the existing native-screen-room-smoke/Web interop harness next, with a genuinely decodable synthetic H264 fixture through the existing encoder path. Preserve both SDP roles, Screen/camera association, separate live/original permission revisions, source replacement, real joins, identities and Saved original bytes. Structural VCL is not a decoder result; add no general framework/runtime dependency merely for this proof.

Read ticket questions261/264 before work. If an existing Mac access route is supplied, first run sh scripts/native-macos-devices-check.sh there and address actual Rust/SDK/ABI/link failures. Real assisted folder and Pixel/thermal evidence remain separate pending261. Overall Review is still premature. No attachments, packaging, signing, installation, publication, commits, branches, cleanup, subagents or subtickets were created.

Local machine-readable evidence uses work/task155-macos-screen-parallel-*.json and the retained bounded manifests. These files are not ticket attachments.
