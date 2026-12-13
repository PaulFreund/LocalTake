<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useMediaQuery } from "@vueuse/core";
import {
  Camera,
  CameraOff,
  Check,
  ChevronUp,
  Circle,
  Ellipsis,
  LayoutGrid,
  LogOut,
  LoaderCircle,
  Maximize2,
  Mic,
  MicOff,
  Pause,
  Play,
  ScreenShare,
  ScreenShareOff,
  Square,
  Video,
  VideoOff,
  Flag,
} from "@lucide/vue";
import {
  KINDS,
  markerEnabled,
  markerSummary,
  matchMarkerKey,
} from "../core/markers.js";
import { Alert, AlertDescription } from "@/ui/components/alert";
import { Button } from "@/ui/components/button";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/ui/components/tooltip";
import Disclosure from "@/ui/patterns/Disclosure.vue";
import StatusBadge from "@/ui/patterns/StatusBadge.vue";
import { describeIceRoute } from "../live/statistics";
import ControlButton from "./ControlButton.vue";
import StreamVideo from "./StreamVideo.vue";
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/ui/components/dropdown-menu";
import {
  act,
  duration,
  initial,
  freeDevices,
  statusLabel,
  statusTone,
  studio,
} from "./state";

const dev = import.meta.env.DEV;
const props = defineProps<{ activeView: boolean }>();
const shortcutStorageKey = "localtake-studio-shortcuts";
const shortcutsEnabled = ref(true);
try {
  shortcutsEnabled.value = localStorage.getItem(shortcutStorageKey) !== "off";
} catch {
  // Storage may be disabled in private browsing.
}
watch(shortcutsEnabled, (enabled) => {
  try {
    localStorage.setItem(shortcutStorageKey, enabled ? "on" : "off");
  } catch {
    // Keep the setting for this page.
  }
});
const localCamera = computed(() =>
  studio.value.capture.sources.find(
    (s) => s.id === studio.value.capture.selectedCamera,
  ),
);
const remotes = computed(() => [...studio.value.mesh.remotes.values()]);
const issue = computed(
  () => remotes.value.find((r) => r.connectionIssue)?.connectionIssue,
);
const screens = computed(() => [
  ...studio.value.capture.sources
    .filter((s) => s.kind === "screen")
    .map((s) => ({ id: s.id, stream: s.stream, name: "Dein Bildschirm" })),
  ...remotes.value
    .filter((r) => r.peer.media.sharing && !r.peer.media.livePaused)
    .map((r) => ({ id: r.id, stream: r.screen, name: r.peer.name })),
]);
// Same view choices as the native studio: Raster or Fokus on one source,
// with the own camera as a small picture. View state only.
const layout = ref<"raster" | "fokus">("raster");
const focusId = ref("");
const showSelf = ref(true);
// View only: camera tiles fill instead of fit; own picture in one of 4 corners.
const fillTiles = ref(false);
const selfCorner = ref(3);
const cornerClass = () =>
  [
    "top-3 left-3",
    "top-3 right-3",
    "bottom-3 left-3",
    "right-3 bottom-3",
  ][selfCorner.value];
// Markers while the take records: A/B always, C when enabled in settings.
const takeRecording = computed(
  () => studio.value.room.state?.take?.phase === "recording",
);
const markerButtons = computed(() =>
  studio.value.markers.markers
    .map((m, index) => ({
      index,
      label: m.name,
      key: m.key,
      count: studio.value.takeMarkers.filter((t) => t.kind === KINDS[index])
        .length,
    }))
    .filter((b) => markerEnabled(studio.value.markers, b.index)),
);
// Desktop shortcuts like the native studio: M microphone, V camera, 1/2 view.
// Typing in a field or with a modifier never triggers them.
const shortcut = (event: KeyboardEvent) => {
  if (
    !props.activeView ||
    !shortcutsEnabled.value ||
    event.repeat ||
    event.defaultPrevented ||
    event.isComposing ||
    document.querySelector('[role="dialog"][data-state="open"], dialog[open]')
  )
    return;
  const target = event.target as HTMLElement | null;
  if (
    target?.closest(
      "input, textarea, select, [contenteditable], [role=menu], [role=tablist]",
    )
  )
    return;
  // Marker shortcuts (Paul 04.12.) may use Strg/Alt/Umschalt.
  if (takeRecording.value && !event.metaKey) {
    const index = matchMarkerKey(studio.value.markers, event);
    if (index !== undefined && studio.value.mark(index)) {
      event.preventDefault();
      return;
    }
  }
  if (event.ctrlKey || event.altKey || event.metaKey) return;
  const key = event.key.toLowerCase();
  if (key === "m") void act(() => studio.value.mute("audio"));
  else if (key === "v") void act(() => studio.value.mute("video"));
  else if (key === "1") layout.value = "raster";
  else if (key === "2") layout.value = "fokus";
  else return;
  event.preventDefault();
};
// Quiet mode while recording: the control bar fades after 4 s without input;
// any movement, touch, key or focus brings it back. The status line with REC,
// time, "gesichert bis" and errors always stays visible.
const calm = ref(false);
let calmTimer: ReturnType<typeof setTimeout> | undefined;
const wake = () => {
  calm.value = false;
  clearTimeout(calmTimer);
  if (studio.value.recording && !narrow.value)
    calmTimer = setTimeout(
      () => (calm.value = !!studio.value.recording && !failedSources.value.length),
      4000,
    );
};
watch(
  () => !!studio.value.recording,
  () => wake(),
);
const wakeEvents = ["pointermove", "pointerdown", "keydown", "focusin"] as const;
onMounted(() => {
  window.addEventListener("keydown", shortcut);
  for (const name of wakeEvents) window.addEventListener(name, wake);
});
onBeforeUnmount(() => {
  window.removeEventListener("keydown", shortcut);
  for (const name of wakeEvents) window.removeEventListener(name, wake);
  clearTimeout(calmTimer);
});
const wide = useMediaQuery("(min-width: 1024px)");
const tileIds = computed(() => [
  ...remotes.value.map((r) => `cam-${r.id}`),
  ...screens.value.map((s) => `scr-${s.id}`),
]);
const focused = computed(() => {
  const ids = tileIds.value;
  if (layout.value !== "fokus" || ids.length < 2) return "";
  return ids.includes(focusId.value)
    ? focusId.value
    : ids.find((id) => id.startsWith("scr-")) || ids[0];
});
const focus = (id: string) => {
  focusId.value = id;
  layout.value = "fokus";
};
// Remote audio plays through these elements: layouts only change classes,
// so no tile is remounted when the view changes.
const tileClass = (id: string) =>
  focused.value
    ? id === focused.value
      ? wide.value
        ? "order-first col-start-1 ring-3 ring-sky-500"
        : "order-first col-span-3 ring-3 ring-sky-500"
      : ""
    : "";
const tileStyle = (id: string) => {
  const span = tileIds.value.length - 1;
  return focused.value === id && wide.value
    ? { gridRow: `span ${span} / span ${span}` }
    : undefined;
};
const gridClass = computed(() =>
  !tileIds.value.length
    ? "mx-auto w-full max-w-5xl"
    : focused.value
      ? wide.value
        ? "grid-cols-[minmax(0,1fr)_14rem]"
        : "grid-cols-3"
      : tileIds.value.length > 1
        ? "sm:grid-cols-2"
        : "mx-auto w-full max-w-5xl",
);
const pip = computed(() => tileIds.value.length > 0);
defineEmits<{ settings: [] }>();
const narrow = useMediaQuery("(max-width: 639px)");
// Device menus at the buttons: the first camera/microphone is switched in place.
// The quick menus act on what the room hears and sees: the live camera
// (otherwise the first), the first microphone.
const sourceOf = (kind: "audio" | "video") =>
  (kind === "video"
    ? studio.value.capture.sources.find(
        (s) => s.id === studio.value.capture.selectedCamera,
      )
    : undefined) ?? studio.value.capture.sources.find((s) => s.kind === kind);
// Devices used by another source are left out, like the native lists.
const deviceList = (kind: "audio" | "video") =>
  freeDevices(kind, sourceOf(kind));
const sourcesLocked = () => studio.value.sourceControlsLocked;
const pickDevice = (kind: "audio" | "video", deviceId: string) => {
  const source = sourceOf(kind);
  if (source && source.settings.deviceId !== deviceId)
    act(() => studio.value.switchSource(source.id, deviceId));
};
const preparing = computed(
  () =>
    studio.value.pendingStart ||
    studio.value.room.state?.take?.phase === "preparing",
);
const active = computed(
  () =>
    !preparing.value &&
    studio.value.room.state?.take?.phase !== "stopping" &&
    (!!studio.value.recording ||
      (studio.value.isHost && studio.value.groupActive)),
);
const ownTracks = computed(() => {
  const recording = studio.value.recording;
  if (recording?.status.state !== "recording") return [];
  return recording.status.sources.filter(
    (source) =>
      source.state === "recording" &&
      source.capturedSeconds > 0 &&
      recording.hasSource(source.trackId),
  );
});
const ownRecordingStatus = computed(() => {
  const s = studio.value;
  if (s.recording?.status.state === "finalizing")
    return "Eigene Originale werden gesichert.";
  if (ownTracks.value.length) {
    return ownTracks.value.every((source) => source.kind === "audio")
      ? "Eigene Aufnahme läuft · nur Ton"
      : "Eigene Aufnahme läuft";
  }
  if (s.recording && !preparing.value)
    return "Keine eigene Aufnahmespur aktiv.";
  if (takeRecording.value) {
    const reason =
      s.room.state?.take?.excluded?.[s.room.credentials?.participantId ?? ""];
    return reason
      ? `Raum nimmt auf · du nicht. ${reason}`
      : "Raum nimmt auf · du nicht.";
  }
  if (s.room.state?.take?.phase === "stopping")
    return "Der Raum sichert Originale.";
  return "";
});
const blocked = computed(() => {
  return studio.value.startBlocked;
});
const lastState = () => {
  const s = studio.value;
  const state = s.currentSession?.participants.find((p) => p.self)?.state;
  return s.currentSession?.id === s.lastRecording?.meta.recordingId &&
    (state === "partial" || state === "unverified")
    ? state
    : s.lastRecording?.status.state || "";
};
const failedSources = computed(
  () => studio.value.recording?.status.sources.filter((s) => s.error) || [],
);
const diagnostics = () =>
  JSON.stringify(
    remotes.value.map((r) => ({
      name: r.peer.name,
      connection: r.pc.connectionState,
      ice: r.pc.iceConnectionState,
      gathering: r.pc.iceGatheringState,
      signaling: r.pc.signalingState,
      local: r.pc.localDescription?.type,
      remote: r.pc.remoteDescription?.type,
      makingOffer: r.makingOffer,
      tracks: r.stream.getTracks().map((t) => ({
        kind: t.kind,
        muted: t.muted,
        enabled: t.enabled,
        state: t.readyState,
      })),
      transceivers: r.pc.getTransceivers().map((t) => ({
        mid: t.mid,
        direction: t.direction,
        current: t.currentDirection,
        sender: t.sender.track?.kind,
        receiver: t.receiver.track.kind,
        muted: t.receiver.track.muted,
      })),
      localCandidates: r.pc.localDescription?.sdp.match(/a=candidate:.*/g),
      remoteCandidates: r.pc.remoteDescription?.sdp.match(/a=candidate:.*/g),
      control: r.control?.readyState,
      files: r.files?.readyState,
    })),
    null,
    2,
  );
const restartIce = () => {
  for (const r of studio.value.mesh.remotes.values()) r.pc.restartIce();
};
const pill =
  "inline-flex items-center gap-1.5 rounded-full bg-black/60 px-2 py-0.5 text-xs text-white backdrop-blur-sm";
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col gap-4 p-4 md:p-6">
    <Alert v-if="issue" role="status">
      <AlertDescription class="flex flex-wrap items-center gap-3">
        <span class="flex-1">{{ issue }}</span>
        <Button variant="outline" size="sm" @click="studio.mesh.retry()"
          >Erneut verbinden</Button
        >
      </AlertDescription>
    </Alert>
    <Alert v-if="studio.excludedRecorders.length" role="status">
      <AlertDescription>
        <p v-for="peer in studio.excludedRecorders" :key="peer.id">
          {{ peer.name }} nimmt nicht auf. {{ peer.reason }}
        </p>
      </AlertDescription>
    </Alert>
    <Alert
      v-if="failedSources.length"
      role="alert"
      class="border-destructive text-destructive"
    >
      <AlertDescription>
        Aufnahmefehler:
        {{ failedSources.map((s) => `${s.label}: ${s.error}`).join(" · ") }}.
        Die übrigen Spuren laufen weiter. Bereits gesicherte Dateien bleiben
        erhalten.
      </AlertDescription>
    </Alert>
    <Disclosure v-if="dev && remotes.length" title="Verbindungsdiagnose">
      <pre class="max-h-72 overflow-auto rounded-md bg-muted p-3 text-xs">{{
        diagnostics()
      }}</pre>
      <Button variant="outline" size="sm" class="mt-2" @click="restartIce"
        >ICE neu versuchen</Button
      >
    </Disclosure>

    <div class="relative flex min-w-0 flex-1 flex-col justify-center">
      <div
        class="grid min-w-0 content-center items-center gap-3"
        :class="gridClass"
      >
        <article
          v-show="!pip || showSelf"
          class="aspect-video min-h-0 min-w-0 overflow-hidden rounded-xl bg-neutral-950 dark:bg-neutral-900"
          :class="
            pip
              ? `absolute ${cornerClass()} z-10 w-36 cursor-pointer shadow-lg ring-2 ring-white/70 sm:w-56`
              : 'relative'
          "
          :title="pip ? 'Klicken: eigenes Bild in die nächste Ecke' : undefined"
          @click="pip && (selfCorner = (selfCorner + 1) % 4)"
        >
          <StreamVideo
            :stream="localCamera?.stream || null"
            muted
            :hidden="studio.capture.camMuted"
          />
          <div
            v-if="!localCamera || studio.capture.camMuted"
            class="absolute inset-0 grid place-items-center text-neutral-500"
          >
            <CameraOff
              v-if="studio.capture.camMuted"
              class="size-8"
              aria-label="Kamera aus"
            />
            <Camera v-else class="size-8" aria-label="Keine Kamera" />
          </div>
          <div class="absolute top-3 left-3 flex gap-1.5">
            <span v-if="studio.recording" :class="pill"
              ><span
                class="size-2 animate-pulse rounded-full bg-red-500"
                aria-hidden="true"
              />REC</span
            >
            <span v-if="localCamera?.synthetic && !pip" :class="pill"
              >Testquelle</span
            >
          </div>
          <div class="absolute right-3 bottom-3 left-3 flex justify-between">
            <span :class="pill"
              >{{ pip ? "Du" : studio.name || "Du" }}
              <MicOff
                v-if="studio.capture.micMuted"
                class="size-3"
                aria-label="Stumm"
            /></span>
            <span v-if="localCamera && !pip" :class="pill" class="tabular-nums"
              >{{ localCamera.settings.height }}p</span
            >
          </div>
        </article>

        <article
          v-for="remote in remotes"
          :key="`cam-${remote.id}`"
          class="group relative aspect-video min-w-0 cursor-pointer overflow-hidden rounded-xl bg-neutral-950 dark:bg-neutral-900"
          :class="tileClass(`cam-${remote.id}`)"
          :style="tileStyle(`cam-${remote.id}`)"
          @click="focus(`cam-${remote.id}`)"
        >
          <StreamVideo
            :stream="remote.stream"
            remote
            :fill="fillTiles"
            :hidden="remote.peer.media.camMuted || remote.peer.media.livePaused"
          />
          <div
            v-if="
              remote.peer.media.camMuted ||
              remote.peer.media.livePaused ||
              remote.connection !== 'connected'
            "
            class="absolute inset-0 flex flex-col items-center justify-center gap-2 text-neutral-400"
          >
            <span
              class="grid size-14 place-items-center rounded-full bg-neutral-800 text-xl font-medium text-neutral-200"
              >{{ initial(remote.peer.name) }}</span
            >
            <span v-if="remote.peer.media.livePaused" class="text-xs"
              >Live pausiert</span
            >
            <span v-else-if="remote.connection !== 'connected'" class="text-xs"
              >Verbindet …</span
            >
          </div>
          <Button
            variant="secondary"
            size="icon-sm"
            class="absolute top-2 right-2 opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
            :aria-label="`${remote.peer.name} · Kamera fokussieren`"
            @click.stop="focus(`cam-${remote.id}`)"
            ><Maximize2 aria-hidden="true"
          /></Button>
          <div
            class="absolute right-3 bottom-3 left-3 flex justify-between gap-2"
          >
            <span :class="pill" class="min-w-0"
              ><span class="truncate">{{ remote.peer.name }} · Kamera</span>
              <MicOff
                v-if="remote.peer.media.micMuted"
                class="size-3 shrink-0"
                aria-label="Stumm"
            /></span>
            <span
              v-if="remote.connection === 'connected'"
              :class="pill"
              class="tabular-nums max-sm:hidden"
              :title="describeIceRoute(remote.telemetryStats)?.description"
              ><span v-if="describeIceRoute(remote.telemetryStats)"
                >{{ describeIceRoute(remote.telemetryStats)?.label }} ·</span
              >{{ remote.stats.rtt.toFixed(0) }} ms</span
            >
          </div>
        </article>

        <figure
          v-for="screen in screens"
          :key="`scr-${screen.id}`"
          class="group relative aspect-video min-w-0 cursor-pointer overflow-hidden rounded-xl bg-neutral-950 dark:bg-neutral-900"
          :class="tileClass(`scr-${screen.id}`)"
          :style="tileStyle(`scr-${screen.id}`)"
          @click="focus(`scr-${screen.id}`)"
        >
          <StreamVideo :stream="screen.stream" muted />
          <Button
            variant="secondary"
            size="icon-sm"
            class="absolute top-2 right-2 opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
            :aria-label="`${screen.name} · Bildschirm fokussieren`"
            @click.stop="focus(`scr-${screen.id}`)"
            ><Maximize2 aria-hidden="true"
          /></Button>
          <figcaption :class="pill" class="absolute bottom-3 left-3">
            <ScreenShare class="size-3" aria-hidden="true" />{{
              screen.name === "Dein Bildschirm"
                ? screen.name
                : `${screen.name} · Bildschirm`
            }}
          </figcaption>
        </figure>
      </div>
    </div>
    <!-- One status line, then one control bar: record left, leave right. -->
    <p
      class="flex min-h-6 items-center justify-center gap-2 text-center text-sm"
    >
      <span
        class="size-2 shrink-0 rounded-full"
        :class="
          failedSources.length
            ? 'bg-red-500'
            : ownTracks.length
              ? 'animate-pulse bg-red-500'
              : blocked || studio.interruptedTake
                ? 'bg-amber-500'
                : 'bg-emerald-500'
        "
        aria-hidden="true"
      />
      <span v-if="studio.recording && ownTracks.length" class="tabular-nums">
        <span>{{ ownRecordingStatus }} · </span>
        <span class="font-mono">{{
          duration(studio.recording.elapsedSeconds)
        }}</span>
        <span
          class="text-muted-foreground"
          :class="{ 'text-destructive': failedSources.length }"
        >
          · {{
            studio.recording.resumed
              ? "seit Wiederaufnahme gesichert"
              : "gesichert bis"
          }}
          {{ duration(studio.recording.savedThroughSeconds)
          }}{{ failedSources.length ? " · Spur ausgefallen" : "" }}</span
        >
      </span>
      <span v-else-if="ownRecordingStatus && !studio.interruptedTake">
        {{ ownRecordingStatus }}
      </span>
      <span v-else-if="preparing" class="text-muted-foreground">{{
        studio.room.state?.take?.phase === "preparing"
          ? "Aufnahme wird vorbereitet …"
          : "Gemeinsamer Start …"
      }}</span>
      <template v-else-if="studio.recoveryNeedingFolder">
        <span class="text-muted-foreground">{{
          studio.folderSupported
            ? "Wähle den ursprünglichen Aufnahmeordner."
            : "Für die Ordnerfreigabe Desktop-Chrome oder Edge verwenden."
        }}</span>
        <Button
          v-if="studio.folderSupported"
          size="sm"
          variant="outline"
          :disabled="studio.storageChoosing || studio.probing || !!studio.busy"
          @click="act(() => studio.folder())"
          >Originalordner wählen</Button
        >
      </template>
      <template v-else-if="studio.recoveryReadState">
        <span class="text-muted-foreground">{{
          studio.recoveryReadState === "checking"
            ? "Originale werden geprüft …"
            : "Die Originale konnten gerade nicht gelesen werden."
        }}</span>
        <Button
          size="sm"
          variant="outline"
          :disabled="
            studio.recoveryReadState === 'checking' ||
            studio.storageChoosing ||
            !!studio.busy
          "
          @click="act(() => studio.inspectRecoveryOriginals(true))"
          >Originale erneut prüfen</Button
        >
      </template>
      <template v-else-if="studio.interruptedTake">
        <span class="text-muted-foreground">{{
          studio.resumeBlocked || "Die lokale Aufnahme wurde unterbrochen."
        }}</span>
        <Button
          size="sm"
          variant="outline"
          :disabled="!!studio.resumeBlocked"
          @click="act(() => studio.resumeRecording())"
          >Aufnahme fortsetzen</Button
        >
      </template>
      <!-- Only after an explicit opt-out (settings); no consent step otherwise. -->
      <template v-else-if="studio.optedOut">
        <span class="text-muted-foreground">Du wirst nicht aufgenommen.</span>
        <Button size="sm" variant="outline" @click="act(() => studio.arm(true))"
          >Doch aufnehmen</Button
        >
      </template>
      <span v-else-if="blocked" class="text-muted-foreground">{{
        blocked
      }}</span>
      <StatusBadge
        v-else-if="studio.lastRecording"
        :label="statusLabel(lastState())"
        :tone="statusTone(lastState())"
      />
      <span v-else class="text-muted-foreground">Bereit zur Aufnahme</span>
    </p>
    <span role="status" class="sr-only">{{ ownRecordingStatus }}</span>
    <p
      v-if="
        ownTracks.length && (studio.capture.micMuted || studio.capture.camMuted)
      "
      class="text-center text-xs text-muted-foreground"
    >
      {{
        [
          studio.capture.micMuted && "Originalton stumm",
          studio.capture.camMuted && "Originalbild schwarz",
        ]
          .filter(Boolean)
          .join(" · ")
      }}
    </p>
    <p
      v-if="studio.browserRecordingBudget"
      class="text-center text-xs text-muted-foreground"
    >
      {{ studio.browserRecordingBudget }}
    </p>
    <p
      v-if="
        studio.room.state?.take?.phase === 'done' &&
        studio.room.state.take.reason
      "
      class="mx-auto max-w-4xl px-2 text-center text-xs text-muted-foreground"
    >
      {{ studio.room.state.take.reason }}
    </p>
    <p
      v-if="takeRecording && studio.takeMarkers.length"
      class="mx-auto max-w-4xl truncate px-2 text-center text-xs text-muted-foreground"
    >
      Marker: {{ markerSummary(studio.takeMarkers) }}
    </p>
    <div
      class="mx-auto flex w-full max-w-4xl flex-wrap items-end justify-center gap-1 pb-[max(0px,env(safe-area-inset-bottom))] transition-opacity duration-300"
      :class="{ 'pointer-events-none opacity-0': calm && !narrow }"
      role="toolbar"
      aria-label="Steuerleiste"
    >
      <ControlButton
        v-if="
          (studio.isHost || !studio.room.credentials || !!studio.recording) &&
          studio.room.state?.take?.phase !== 'stopping' &&
          studio.recording?.status.state !== 'finalizing'
        "
        record
        :label="
          preparing
            ? studio.isHost || !studio.room.state
              ? 'Abbrechen'
              : 'Vorbereitung …'
            : active
              ? 'Stoppen'
              : 'Aufnehmen'
        "
        :description="
          preparing
            ? 'Die Aufnahme startet, sobald alle Geräte vorbereitet sind.'
            : active
              ? studio.isHost
                ? 'Aufnahme für alle stoppen'
                : 'Lokal stoppen'
              : blocked || 'Aufnahme starten'
        "
        :disabled="
          !!blocked &&
          !active &&
          !(preparing && (studio.isHost || !studio.room.state))
        "
        :aria-busy="preparing"
        @click="act(() => studio.record())"
      >
        <LoaderCircle
          v-if="preparing"
          class="animate-spin"
          aria-hidden="true"
        />
        <Square v-else-if="active" fill="currentColor" aria-hidden="true" />
        <Circle v-else fill="currentColor" aria-hidden="true" />
      </ControlButton>
      <span class="hidden w-4 shrink-0 sm:block" aria-hidden="true" />
      <template v-if="takeRecording">
        <ControlButton
          v-for="marker in markerButtons"
          :key="marker.index"
          :label="marker.count ? `${marker.label} · ${marker.count}` : marker.label"
          :description="`Marker setzen: ${marker.label}${marker.key ? ` (Taste ${marker.key})` : ''}`"
          @click="studio.mark(marker.index)"
        >
          <Flag aria-hidden="true" />
        </ControlButton>
      </template>
      <ControlButton
        :label="studio.capture.micMuted ? 'Stumm' : 'Mikrofon'"
        :description="
          studio.capture.micMuted
            ? 'Mikrofon einschalten (Taste M)'
            : 'Stummschalten – auch im Original (Taste M)'
        "
        :off="studio.capture.micMuted"
        @click="act(() => studio.mute('audio'))"
      >
        <MicOff v-if="studio.capture.micMuted" aria-hidden="true" />
        <Mic v-else aria-hidden="true" />
        <template #menu>
          <DropdownMenu>
            <DropdownMenuTrigger
              class="flex size-6 items-center justify-center rounded-md bg-background/80 text-muted-foreground hover:text-foreground"
              aria-label="Mikrofon wählen"
              ><ChevronUp class="size-3.5" aria-hidden="true"
            /></DropdownMenuTrigger>
            <DropdownMenuContent side="top" align="start" class="w-72">
              <DropdownMenuLabel>Mikrofon</DropdownMenuLabel>
              <template v-if="sourceOf('audio')">
                <DropdownMenuItem
                  v-for="(d, i) in deviceList('audio')"
                  :key="d.deviceId || i"
                  :disabled="sourcesLocked()"
                  @select="pickDevice('audio', d.deviceId)"
                >
                  <Check
                    class="size-4"
                    :class="
                      d.deviceId === sourceOf('audio')!.settings.deviceId
                        ? ''
                        : 'invisible'
                    "
                    aria-hidden="true"
                  />{{ d.label || `Mikrofon ${i + 1}` }}
                </DropdownMenuItem>
              </template>
              <DropdownMenuItem
                v-else
                :disabled="sourcesLocked()"
                @select="act(() => studio.addExtra('audio'))"
                >Mikrofon hinzufügen</DropdownMenuItem
              >
              <DropdownMenuSeparator />
              <DropdownMenuItem @select="$emit('settings')"
                >Alle Geräteeinstellungen</DropdownMenuItem
              >
            </DropdownMenuContent>
          </DropdownMenu>
        </template>
      </ControlButton>
      <span class="sr-only">
        Mikrofon live und im Original
        {{ studio.capture.micMuted ? "stumm" : "an" }}. Kamera live und im
        Original {{ studio.capture.camMuted ? "aus" : "an" }}.
      </span>
      <ControlButton
        :label="studio.capture.camMuted ? 'Kamera aus' : 'Kamera'"
        :description="
          studio.capture.camMuted
            ? 'Kamera einschalten (Taste V)'
            : 'Kamera ausschalten – auch im Original (Taste V)'
        "
        :off="studio.capture.camMuted"
        @click="act(() => studio.mute('video'))"
      >
        <VideoOff v-if="studio.capture.camMuted" aria-hidden="true" />
        <Video v-else aria-hidden="true" />
        <template #menu>
          <DropdownMenu>
            <DropdownMenuTrigger
              class="flex size-6 items-center justify-center rounded-md bg-background/80 text-muted-foreground hover:text-foreground"
              aria-label="Kamera wählen"
              ><ChevronUp class="size-3.5" aria-hidden="true"
            /></DropdownMenuTrigger>
            <DropdownMenuContent side="top" align="start" class="w-72">
              <DropdownMenuLabel>Kamera</DropdownMenuLabel>
              <template v-if="sourceOf('video')">
                <DropdownMenuItem
                  v-for="(d, i) in deviceList('video')"
                  :key="d.deviceId || i"
                  :disabled="sourcesLocked()"
                  @select="pickDevice('video', d.deviceId)"
                >
                  <Check
                    class="size-4"
                    :class="
                      d.deviceId === sourceOf('video')!.settings.deviceId
                        ? ''
                        : 'invisible'
                    "
                    aria-hidden="true"
                  />{{ d.label || `Kamera ${i + 1}` }}
                </DropdownMenuItem>
              </template>
              <DropdownMenuItem
                v-else
                :disabled="sourcesLocked()"
                @select="act(() => studio.addExtra('video'))"
                >Kamera hinzufügen</DropdownMenuItem
              >
              <DropdownMenuSeparator />
              <DropdownMenuItem @select="$emit('settings')"
                >Alle Geräteeinstellungen</DropdownMenuItem
              >
            </DropdownMenuContent>
          </DropdownMenu>
        </template>
      </ControlButton>
      <ControlButton
        class="max-sm:hidden"
        :label="studio.capture.screenTrack ? 'Teilen beenden' : 'Bildschirm'"
        :active="!!studio.capture.screenTrack"
        @click="act(() => studio.screen())"
      >
        <ScreenShareOff v-if="studio.capture.screenTrack" aria-hidden="true" />
        <ScreenShare v-else aria-hidden="true" />
      </ControlButton>
      <DropdownMenu>
        <DropdownMenuTrigger as-child>
          <ControlButton :label="narrow ? 'Mehr' : 'Ansicht'">
            <Ellipsis v-if="narrow" aria-hidden="true" />
            <LayoutGrid v-else aria-hidden="true" />
          </ControlButton>
        </DropdownMenuTrigger>
        <DropdownMenuContent side="top" align="center" class="w-72">
          <DropdownMenuLabel>Ansicht</DropdownMenuLabel>
          <DropdownMenuCheckboxItem
            :model-value="layout === 'raster'"
            @select="layout = 'raster'"
            >Raster (Taste 1)</DropdownMenuCheckboxItem
          >
          <DropdownMenuCheckboxItem
            :model-value="layout === 'fokus'"
            @select="layout = 'fokus'"
            >Fokus (Taste 2)</DropdownMenuCheckboxItem
          >
          <DropdownMenuCheckboxItem
            :model-value="showSelf"
            @select="showSelf = !showSelf"
            >Eigenes Bild</DropdownMenuCheckboxItem
          >
          <DropdownMenuCheckboxItem
            :model-value="fillTiles"
            @select="fillTiles = !fillTiles"
            >Kamerabilder füllen</DropdownMenuCheckboxItem
          >
          <DropdownMenuCheckboxItem
            :model-value="shortcutsEnabled"
            @select="shortcutsEnabled = !shortcutsEnabled"
            >Tastenkürzel im Studio</DropdownMenuCheckboxItem
          >
          <DropdownMenuSeparator />
          <DropdownMenuLabel>Liveübertragung</DropdownMenuLabel>
          <DropdownMenuCheckboxItem
            :model-value="studio.mesh.paused"
            :disabled="studio.mesh.pausing"
            @select="act(() => studio.pauseLive())"
            >{{
              studio.mesh.pausing
                ? "Liveübertragung wird umgeschaltet …"
                : "Liveübertragung pausieren (Aufnahme läuft weiter)"
            }}</DropdownMenuCheckboxItem
          >
          <DropdownMenuCheckboxItem
            :model-value="studio.mesh.economyVideo"
            @select="
              act(() => studio.mesh.setEconomyVideo(!studio.mesh.economyVideo))
            "
            >Livebild sparsam senden</DropdownMenuCheckboxItem
          >
          <template v-if="narrow">
            <DropdownMenuSeparator />
            <DropdownMenuItem @select="act(() => studio.screen())">{{
              studio.capture.screenTrack
                ? "Bildschirm teilen beenden"
                : "Bildschirm teilen"
            }}</DropdownMenuItem>
          </template>
        </DropdownMenuContent>
      </DropdownMenu>
      <span class="hidden w-8 shrink-0 sm:block" aria-hidden="true" />
      <ControlButton
        v-if="studio.room.credentials"
        danger
        label="Verlassen"
        description="Raum verlassen"
        @click="act(() => studio.leave())"
      >
        <LogOut aria-hidden="true" />
      </ControlButton>
    </div>
  </div>
</template>
