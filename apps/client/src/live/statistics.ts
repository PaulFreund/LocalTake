// Read only the report already collected for adaptation; no extra getStats call.
export function summarizeRtc(report: RTCStatsReport) {
  let pair: Record<string, unknown> | undefined;
  let transport: Record<string, unknown> | undefined;
  const media: Record<string, unknown>[] = [];
  report.forEach((stat) => {
    if (stat.type === "transport" && stat.selectedCandidatePairId) {
      pair = report.get(stat.selectedCandidatePairId);
      transport = {
        dtlsState: stat.dtlsState,
        iceRole: stat.iceRole,
        dtlsRole: stat.dtlsRole,
        tlsVersion: stat.tlsVersion,
        dtlsCipher: stat.dtlsCipher,
      };
    }
    if (
      !pair &&
      stat.type === "candidate-pair" &&
      stat.state === "succeeded" &&
      stat.nominated
    )
      pair = stat;
    if (
      ["inbound-rtp", "outbound-rtp", "remote-inbound-rtp"].includes(
        stat.type,
      ) &&
      media.length < 12
    ) {
      const row: Record<string, unknown> = {};
      for (const key of [
        "id",
        "type",
        "kind",
        "ssrc",
        "timestamp",
        "bytesSent",
        "bytesReceived",
        "packetsSent",
        "packetsReceived",
        "packetsLost",
        "jitter",
        "framesEncoded",
        "framesDecoded",
        "framesDropped",
        "frameWidth",
        "frameHeight",
        "freezeCount",
        "totalFreezesDuration",
        "concealedSamples",
        "totalSamplesReceived",
        "jitterBufferDelay",
        "jitterBufferEmittedCount",
        "roundTripTime",
        "totalEncodeTime",
        "qualityLimitationReason",
      ])
        if (stat[key] !== undefined) row[key] = stat[key];
      media.push(row);
    }
  });
  const candidate = (id: unknown) => {
    const stat = typeof id === "string" ? report.get(id) : undefined;
    return stat
      ? {
          candidateType: stat.candidateType,
          protocol: stat.protocol,
          address: stat.address ?? stat.ip,
          port: stat.port,
          relayProtocol: stat.relayProtocol,
          url: stat.url,
        }
      : null;
  };
  const local = candidate(pair?.localCandidateId);
  const remote = candidate(pair?.remoteCandidateId);
  return {
    at: new Date().toISOString(),
    media,
    transport,
    selectedPair: pair
      ? {
          route:
            local?.candidateType === "relay" ||
            remote?.candidateType === "relay"
              ? "TURN"
              : "direct",
          state: pair.state,
          currentRoundTripTime: pair.currentRoundTripTime,
          availableOutgoingBitrate: pair.availableOutgoingBitrate,
          bytesSent: pair.bytesSent,
          bytesReceived: pair.bytesReceived,
          local,
          remote,
        }
      : null,
  };
}

type Sample = ReturnType<typeof summarizeRtc>;
const finite = (value: unknown) =>
  typeof value === "number" && Number.isFinite(value) ? value : undefined;
function delta(current: unknown, previous: unknown) {
  const end = finite(current);
  const start = finite(previous);
  return end !== undefined && start !== undefined && end >= start
    ? end - start
    : undefined;
}

export function receptionWindow(
  id: string,
  last: Sample | undefined,
  current: Sample,
) {
  const stats = {
    audio: { rate: 0, received: 0, lost: 0 },
    video: { rate: 0, received: 0, lost: 0 },
  };
  let audioDelay = 0;
  let audioSamples = 0;
  let videoFps = 0;
  let width = 0;
  let height = 0;
  for (const row of current.media) {
    if (
      row.type !== "inbound-rtp" ||
      (row.kind !== "audio" && row.kind !== "video")
    )
      continue;
    const before = last?.media.find(
      (sample) => sample.id === row.id && sample.ssrc === row.ssrc,
    );
    if (!before) continue;
    const ms = delta(row.timestamp, before.timestamp);
    const bytes = delta(row.bytesReceived, before.bytesReceived);
    if (!ms || bytes === undefined) continue;
    const kind = stats[row.kind];
    kind.rate += (8 * bytes) / ms;
    const received = delta(row.packetsReceived, before.packetsReceived);
    const lost = delta(row.packetsLost, before.packetsLost);
    if (received !== undefined && lost !== undefined) {
      kind.received += received;
      kind.lost += lost;
    }
    if (row.kind === "audio") {
      const delay = delta(row.jitterBufferDelay, before.jitterBufferDelay);
      const emitted = delta(
        row.jitterBufferEmittedCount,
        before.jitterBufferEmittedCount,
      );
      if (delay !== undefined && emitted) {
        audioDelay += delay;
        audioSamples += emitted;
      }
    } else {
      const frames = delta(row.framesDecoded, before.framesDecoded);
      videoFps += ((frames ?? 0) * 1000) / ms;
      const w = finite(row.frameWidth) ?? 0;
      const h = finite(row.frameHeight) ?? 0;
      if (w * h > width * height) [width, height] = [w, h];
    }
  }
  const rate = (value: number) =>
    value > 0 ? Math.min(1_000_000, Math.round(value)) : undefined;
  const loss = ({ received, lost }: typeof stats.audio) =>
    received + lost > 0 ? (lost * 100) / (received + lost) : undefined;
  return {
    received: {
      id,
      audioKbps: rate(stats.audio.rate),
      audioLoss: loss(stats.audio),
      videoKbps: rate(stats.video.rate),
      videoLoss: loss(stats.video),
      videoFps: videoFps > 0 ? Math.min(1000, videoFps) : undefined,
      width: width || undefined,
      height: height || undefined,
    },
    audioBufferMs:
      audioSamples > 0 ? (1000 * audioDelay) / audioSamples : undefined,
  };
}

// Display the selected route, not the configured ICE servers. A direct host
// connection needs no STUN mapping, even when a STUN server is configured.
export function describeIceRoute(stats?: ReturnType<typeof summarizeRtc>) {
  const pair = stats?.selectedPair;
  if (!pair || pair.state !== "succeeded") return null;
  const types = [pair.local?.candidateType, pair.remote?.candidateType];
  if (types.includes("relay"))
    return {
      label: "TURN",
      description: "Verschlüsselte Verbindung über den TURN-Relay.",
    };
  if (types.includes("srflx") || types.includes("prflx"))
    return {
      label: "STUN",
      description: "Direkte Verbindung mit NAT-Erkennung über STUN.",
    };
  if (types.every((type) => type === "host"))
    return {
      label: "Direkt",
      description:
        "Direkte Verbindung ohne Relay und ohne STUN-Adressabbildung.",
    };
  return null;
}
