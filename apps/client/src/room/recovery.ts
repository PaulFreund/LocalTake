import type {
  RecordingMeta,
  RecordingStatus,
  RoomState,
} from "../../../../packages/protocol/src/index.js";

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

// A signaling reconnect keeps its actual recorder; a new page has no recorder
// to back an old "recording" status. Never imply a seamless capture resume.
export function reconnectedRecordingStatus(
  local: RecordingStatus | undefined,
  previous: RecordingStatus | null | undefined,
): RecordingStatus | null {
  if (local) return local;
  if (!previous || !["recording", "finalizing"].includes(previous.state))
    return null;
  return {
    ...previous,
    state: "partial",
    sources: previous.sources.map((source) =>
      ["recording", "finalizing"].includes(source.state)
        ? {
            ...source,
            state: "partial",
            warning:
              "Aufnahme durch Neuladen unterbrochen. Gesicherte Segmente bleiben im Aufnahmeordner erhalten.",
          }
        : source,
    ),
  };
}
