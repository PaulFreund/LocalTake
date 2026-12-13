// Compare media timestamps with the requested recording window, never the time
// spent closing files. Small capture/stop scheduling delays are tolerated.
import type { Inventory, RecordingMeta, TrackMeta } from "./index.js";
export type CaptureWindow = { startMs: number; stopMs: number };
export type MediaInterval = { startMs: number; endMs: number };
export type MediaCoverage = {
  label: string;
  startMs?: number;
  endMs?: number;
  savedMs: number;
  frameRate?: number;
  intervals?: MediaInterval[];
};
export function captureClockIssue(tracks: readonly TrackMeta[]) {
  if (new Set(tracks.map((track) => track.clock.epoch)).size > 1)
    return "Zeitbasenwechsel innerhalb der Aufnahme: gemeinsamer Zeitraum nicht eindeutig belegt.";
}
export function cameraGapIssue(missingUs: number, frameRate = 30) {
  if (missingUs > Math.max(250_000, 2_000_000 / frameRate))
    return `Kameraaufnahme enthält ${(missingUs / 1e6).toFixed(2)} s ohne neues Bild.`;
}
function union(intervals: MediaInterval[]) {
  const merged: MediaInterval[] = [];
  for (const interval of [...intervals].sort((a, b) => a.startMs - b.startMs)) {
    if (!(interval.endMs > interval.startMs)) continue;
    const previous = merged.at(-1);
    if (previous && interval.startMs <= previous.endMs)
      previous.endMs = Math.max(previous.endMs, interval.endMs);
    else merged.push({ ...interval });
  }
  return merged;
}
export function trackWindow(
  recording: RecordingMeta,
  trackId: string,
): CaptureWindow | undefined {
  return recording.trackWindows?.find((track) => track.trackId === trackId);
}
export function inventoryCoverage(
  inventory: Inventory,
): (MediaCoverage & { trackId: string })[] {
  const intervals = new Map<
    string,
    {
      trackId: string;
      label: string;
      frameRate?: number;
      intervals: MediaInterval[];
    }
  >();
  const tracks = new Map(
    inventory.tracks.map((track) => [
      `${track.trackId}/${track.epochId}`,
      track,
    ]),
  );
  for (const track of inventory.tracks) {
    const media = intervals.get(track.trackId);
    if (!media)
      intervals.set(track.trackId, {
        trackId: track.trackId,
        label: track.label,
        frameRate: track.frameRate,
        intervals: [],
      });
    else if (
      track.frameRate &&
      (!media.frameRate || track.frameRate < media.frameRate)
    )
      media.frameRate = track.frameRate;
  }
  for (const segment of inventory.segments) {
    const track = tracks.get(`${segment.trackId}/${segment.epochId}`);
    if (!track) continue;
    const startMs = track.localStartMs + segment.mediaStartUs / 1000;
    intervals.get(track.trackId)!.intervals.push({
      startMs,
      endMs: startMs + segment.mediaDurationUs / 1000,
    });
  }
  return Array.from(intervals.values(), (media) => {
    const merged = union(media.intervals);
    return {
      ...media,
      startMs: merged[0]?.startMs,
      endMs: merged.at(-1)?.endMs,
      savedMs: merged.reduce((sum, span) => sum + span.endMs - span.startMs, 0),
    };
  });
}
export function coverageIssue(
  media: MediaCoverage,
  window: CaptureWindow,
): string | undefined {
  const tolerance = Math.max(250, media.frameRate ? 2000 / media.frameRate : 0);
  const intervals =
    media.intervals ??
    (media.startMs === undefined || media.endMs === undefined
      ? []
      : [{ startMs: media.startMs, endMs: media.endMs }]);
  const retained = union(
    intervals.map((span) => ({
      startMs: Math.max(span.startMs, window.startMs),
      endMs: Math.min(span.endMs, window.stopMs),
    })),
  );
  const first = retained[0],
    last = retained.at(-1);
  if (!first || !last || !(media.savedMs > 0))
    return `${media.label}: Aufnahmezeitraum ist nicht nachgewiesen.`;
  const coveredMs = retained.reduce(
    (sum, span) => sum + span.endMs - span.startMs,
    0,
  );
  const missingStart = first.startMs - window.startMs;
  const missingEnd = window.stopMs - last.endMs;
  const missingMedia = Math.max(
    0,
    window.stopMs - window.startMs - Math.min(coveredMs, media.savedMs),
  );
  if (
    missingStart > tolerance ||
    missingEnd > tolerance ||
    missingMedia > tolerance
  )
    return `${media.label}: Aufnahme unvollständig (Anfang fehlt: ${(missingStart / 1000).toFixed(2)} s; Ende fehlt: ${(missingEnd / 1000).toFixed(2)} s; fehlende Mediendauer: ${(missingMedia / 1000).toFixed(2)} s).`;
  if (media.intervals) {
    let coveredUntil = window.startMs;
    for (const span of [...media.intervals].sort(
      (a, b) => a.startMs - b.startMs,
    )) {
      const start = Math.max(span.startMs, window.startMs);
      const end = Math.min(span.endMs, window.stopMs);
      if (end <= start) continue;
      if (start < coveredUntil - tolerance)
        return `${media.label}: Überlappende Medienepochen.`;
      coveredUntil = Math.max(coveredUntil, end);
    }
  }
}

// Old recordings have no requested time window. Compare available sources of
// the same take as well, so an old one-frame clip cannot stay green beside a
// four-second recording. Keep original metadata and media unchanged.
export function takeCoverage<T extends Inventory>(
  inventories: T[],
  expectedMs = 0,
): T[] {
  const clockIssues = inventories.map((inventory) =>
    captureClockIssue(inventory.tracks),
  );
  const mediaByInventory = inventories.map(inventoryCoverage);
  const reference = Math.max(
    expectedMs,
    0,
    ...mediaByInventory.flatMap((tracks, index) =>
      clockIssues[index] ? [] : tracks.map((track) => track.savedMs),
    ),
  );
  return inventories.map((inventory, index) => {
    const clockIssue = clockIssues[index];
    if (clockIssue) {
      return {
        ...inventory,
        complete: false,
        coverageVerified: false,
        issues: [...new Set([...inventory.issues, clockIssue])],
      };
    }
    const tracks = mediaByInventory[index];
    const issues: string[] = [];
    for (const window of inventory.recording.trackWindows ?? []) {
      const track = tracks.find((track) => track.trackId === window.trackId);
      const issue = track
        ? coverageIssue(track, window)
        : "Aufnahmezeitraum für eine ausgewählte Quelle ist nicht nachgewiesen.";
      if (issue) issues.push(issue);
    }
    for (const track of tracks) {
      if (trackWindow(inventory.recording, track.trackId)) continue;
      const tolerance = Math.max(
        500,
        track.frameRate ? 2000 / track.frameRate : 0,
      );
      if (reference - track.savedMs > tolerance)
        issues.push(
          `${track.label}: Aufnahme unvollständig – ${(track.savedMs / 1000).toFixed(2)} s vorhanden; dieser Take umfasst mindestens ${(reference / 1000).toFixed(2)} s.`,
        );
    }
    return issues.length
      ? {
          ...inventory,
          complete: false,
          issues: [...new Set([...inventory.issues, ...issues])],
        }
      : inventory;
  });
}
