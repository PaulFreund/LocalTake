import type {
  RecordingMeta,
  RecordingStatus,
  RoomState,
} from "../../../../packages/protocol/src/index.js";

function admittedParticipant(state: RoomState, participantId: string) {
  const { take } = state;
  if (
    !take?.participants.includes(participantId) ||
    !take.ready.includes(participantId) ||
    take.excluded?.[participantId]
  )
    return undefined;
  return state.peers.find(
    (peer) => peer.id === participantId && peer.connected,
  );
}

export function interruptedActiveTake(
  state: RoomState,
  participantId: string,
  hasOpenOriginals = false,
) {
  const { take } = state;
  const peer = admittedParticipant(state, participantId);
  if (
    take?.phase === "recording" &&
    take.createdAt &&
    take.startAt !== undefined &&
    Number.isFinite(take.startAt) &&
    take.stopAt === undefined &&
    peer &&
    (peer.recording?.recordingId === take.id
      ? peer.recording.state === "recording"
      : hasOpenOriginals)
  )
    return take;
  return null;
}

// A page can reload after admission but before announcing its first status.
// The coordinator still expects this participant to finish the take.
export function unreportedAdmittedTake(
  state: RoomState,
  participantId: string,
) {
  const { take } = state;
  if (
    take?.phase !== "recording" &&
    take?.phase !== "stopping" &&
    !(take?.phase === "done" && take.stopAt !== undefined)
  )
    return null;
  const peer = admittedParticipant(state, participantId);
  return peer && peer.recording?.recordingId !== take.id ? take : null;
}

// The coordinator keeps takes in RAM. After losing that state, no host command
// can stop this old take across all peers. Finalize each returning recorder;
// its stable take id remains usable for collection and a subsequent fresh take.
export function lostCoordinatedTake(
  local: Pick<RecordingMeta, "recordingId" | "roomId"> | undefined,
  room: Pick<RoomState, "roomId" | "take">,
): boolean {
  return (
    !!local?.roomId &&
    local.roomId === room.roomId &&
    local.recordingId !== room.take?.id
  );
}

// Replay the live recorder's state, or retire the status once continuation is
// unavailable or the returning participant stops their original.
export function reconnectedRecordingStatus(
  local: RecordingStatus | undefined,
  previous: RecordingStatus | null | undefined,
): RecordingStatus | null {
  if (local) return local;
  if (!previous || !["recording", "finalizing"].includes(previous.state))
    return null;
  // The recorder's former counters are not evidence of files on this page.
  // The archive scan and the normal transfer inventory check segment receipts
  // independently of the interrupted signaling status.
  return { recordingId: previous.recordingId, state: "partial", sources: [] };
}
