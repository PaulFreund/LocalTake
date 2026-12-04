import { expect, it } from "vitest";
import {
  describeIceRoute,
  receptionWindow,
  summarizeRtc,
} from "../apps/client/src/live/statistics.js";

function summary(local: string, remote: string, state = "succeeded") {
  return summarizeRtc(
    new Map([
      ["local", { id: "local", type: "local-candidate", candidateType: local }],
      [
        "remote",
        { id: "remote", type: "remote-candidate", candidateType: remote },
      ],
      [
        "pair",
        {
          id: "pair",
          type: "candidate-pair",
          localCandidateId: "local",
          remoteCandidateId: "remote",
          state,
        },
      ],
      ["transport", { type: "transport", selectedCandidatePairId: "pair" }],
    ]) as unknown as RTCStatsReport,
  );
}

it.each([
  ["host", "host", "Direkt"],
  ["host", "srflx", "STUN"],
  ["prflx", "host", "STUN"],
  ["srflx", "srflx", "STUN"],
  ["relay", "host", "TURN"],
  ["srflx", "relay", "TURN"],
  ["relay", "relay", "TURN"],
])("labels the selected %s/%s route as %s", (local, remote, label) => {
  expect(describeIceRoute(summary(local, remote))?.label).toBe(label);
});

it("calculates audio buffering from counter differences on the same stream", () => {
  const audio = (
    stamp: number,
    bytes: number,
    delay: number,
    count: number,
    ssrc = 1,
  ) =>
    summarizeRtc(
      new Map([
        [
          "a",
          {
            id: "a",
            type: "inbound-rtp",
            kind: "audio",
            timestamp: stamp,
            ssrc,
            bytesReceived: bytes,
            jitterBufferDelay: delay,
            jitterBufferEmittedCount: count,
          },
        ],
      ]) as unknown as RTCStatsReport,
    );
  const previous = audio(10_000, 20_000, 200, 8000);
  const current = audio(12_000, 31_000, 500, 14_000);
  expect(receptionWindow("sender", previous, current)).toMatchObject({
    received: { audioKbps: 44 },
    audioBufferMs: 50,
  });
  expect(
    receptionWindow("sender", undefined, current).audioBufferMs,
  ).toBeUndefined();
  expect(
    receptionWindow("sender", previous, audio(12_000, 31_000, 400, 8000))
      .audioBufferMs,
  ).toBeUndefined();
  expect(
    receptionWindow("sender", previous, audio(12_000, 100, 1, 200))
      .audioBufferMs,
  ).toBeUndefined();
  expect(
    receptionWindow("sender", previous, audio(12_000, 31_000, 700, 14_000, 2))
      .audioBufferMs,
  ).toBeUndefined();
});

it("does not invent a route before a successful selected pair is available", () => {
  expect(describeIceRoute()).toBeNull();
  expect(describeIceRoute(summary("host", "host", "in-progress"))).toBeNull();
  expect(describeIceRoute(summary("", ""))).toBeNull();
  expect(
    describeIceRoute(summarizeRtc(new Map() as unknown as RTCStatsReport)),
  ).toBeNull();
});
