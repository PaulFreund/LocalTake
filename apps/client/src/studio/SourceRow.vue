<script setup lang="ts">
import { onBeforeUnmount, ref } from "vue";
import { Camera, Mic, MicOff, Radio, ScreenShare, X } from "@lucide/vue";
import { Button } from "@/ui/components/button";
import OptionSelect from "@/ui/patterns/OptionSelect.vue";
import type { CaptureSource } from "../capture/manager.js";
import {
  act,
  duration,
  freeDevices,
  sourceRole,
  statusLabel,
  studio,
} from "./state";

const props = defineProps<{
  source: CaptureSource;
  level: number;
  locked: boolean;
}>();
// Meter like the native client: RMS in dBFS, -60..0 mapped to 0..1.
const meter = () =>
  props.level > 0
    ? Math.min(1, Math.max(0, (20 * Math.log10(props.level) + 60) / 60))
    : 0;
// About 5 s below -80 dBFS: a muted or dead input, never a quiet room.
// A timer, not a watcher: a constant zero level must keep counting.
const quiet = ref(0);
const quietTimer = setInterval(
  () => (quiet.value = props.level < 1e-4 ? quiet.value + 1 : 0),
  150,
);
onBeforeUnmount(() => clearInterval(quietTimer));
const silent = () => props.source.kind === "audio" && quiet.value > 33;
// Functions, not computeds: they read the runtime on every render, see state.ts.
const live = () => studio.value.capture.selectedCamera === props.source.id;
const status = () =>
  (studio.value.recording || studio.value.lastRecording)?.status.sources.find(
    (s) => s.trackId === props.source.id,
  );
// Devices other sources already use are not offered again.
const devices = () =>
  freeDevices(props.source.kind === "audio" ? "audio" : "video", props.source);
// Extra = not the first source of its kind.
const extra = () =>
  studio.value.capture.sources.find((s) => s.kind === props.source.kind)?.id !==
  props.source.id;
// Synthetic or vanished devices are not enumerated; keep them selectable as-is.
const current = () => props.source.settings.deviceId || "";
const listed = () => devices().some((d) => d.deviceId === current());
const detail = () => {
  if (props.source.changing) return "Gerät wird gewechselt …";
  const s = props.source.settings;
  return props.source.kind === "audio"
    ? `${(s.sampleRate || 48000) / 1000} kHz · ${s.channelCount || 1} ch`
    : `${s.width}×${s.height} · ${Math.round(s.frameRate || 30)} fps`;
};
const choose = (deviceId: string) => {
  if (deviceId !== current())
    act(() => studio.value.switchSource(props.source.id, deviceId));
};
const showLive = () =>
  act(async () => {
    studio.value.capture.selectedCamera = props.source.id;
    await studio.value.mesh.refresh();
    studio.value.changed();
  });
const remove = () => {
  studio.value.capture.remove(props.source.id);
  studio.value.invalidate();
};
</script>

<template>
  <div
    class="flex items-start gap-2 rounded-md border p-2"
    :data-source-kind="source.kind"
    :data-source-slot="source.slotId || source.id"
    :class="{ 'border-destructive/50': source.track.readyState === 'ended' }"
  >
    <component
      :is="
        source.kind === 'audio'
          ? Mic
          : source.kind === 'screen'
            ? ScreenShare
            : Camera
      "
      class="mt-2 size-4 shrink-0 text-muted-foreground"
      aria-hidden="true"
    />
    <div class="flex min-w-0 flex-1 flex-col gap-1">
      <OptionSelect
        v-if="source.kind !== 'screen'"
        class="h-8 w-full"
        :aria-label="source.kind === 'audio' ? 'Mikrofon' : 'Kamera'"
        :model-value="current()"
        :disabled="locked || source.changing"
        @update:model-value="choose"
      >
        <option v-if="!listed()" :value="current()">{{ source.label }}</option>
        <option
          v-for="(d, i) in devices()"
          :key="d.deviceId || i"
          :value="d.deviceId"
        >
          {{
            d.label ||
            `${source.kind === "audio" ? "Mikrofon" : "Kamera"} ${i + 1}`
          }}
        </option>
      </OptionSelect>
      <p
        v-else
        class="truncate py-1.5 text-sm font-medium"
        :title="source.label"
      >
        {{ source.label }}
      </p>
      <p
        class="flex flex-wrap items-center gap-1.5 px-1 text-xs text-muted-foreground tabular-nums"
      >
        <span>{{ detail() }}</span>
        <span
          class="rounded-full px-1.5 py-px text-[0.6875rem] font-medium"
          :class="
            sourceRole(source) === 'Live'
              ? 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400'
              : 'bg-muted text-muted-foreground'
          "
          data-source-role
          >{{ sourceRole(source) }}</span
        >
        <span
          v-if="extra()"
          class="rounded-full bg-muted px-1.5 py-px text-[0.6875rem] font-medium"
          >Zusätzlich</span
        >
      </p>
      <div
        v-if="source.kind === 'audio'"
        class="mx-1 flex items-center gap-2"
      >
        <component
          :is="silent() ? MicOff : Mic"
          class="size-3.5 shrink-0"
          :class="silent() ? 'text-amber-500' : 'text-muted-foreground'"
          aria-hidden="true"
        />
        <div
          class="h-2 flex-1 overflow-hidden rounded-full bg-muted"
          role="meter"
          aria-label="Mikrofonpegel"
          aria-valuemin="0"
          aria-valuemax="100"
          :aria-valuenow="Math.round(meter() * 100)"
        >
          <div
            class="h-full rounded-full transition-[width] duration-150"
            :class="meter() > 0.92 ? 'bg-destructive' : 'bg-emerald-500'"
            :style="{ width: `${meter() * 100}%` }"
          />
        </div>
      </div>
      <p
        v-if="source.kind === 'audio' && !status() && (silent() || meter() > 0.92)"
        class="px-1 text-xs text-amber-500"
      >
        {{
          silent() ? "Kein Signal – Mikrofon stumm oder falsch gewählt?" : "Sehr laut"
        }}
      </p>
      <p
        v-if="status()"
        class="px-1 text-xs tabular-nums"
        :class="status()!.error ? 'text-destructive' : 'text-muted-foreground'"
      >
        {{ statusLabel(status()!.state) }} ·
        {{ duration(status()!.savedSeconds) }}
        <span v-if="status()!.error" class="block">{{ status()!.error }}</span>
      </p>
      <p v-if="status()?.warning" class="px-1 text-xs text-amber-500">
        {{ status()!.warning }}
      </p>
    </div>
    <div class="flex shrink-0 items-center gap-0.5 pt-1">
      <Button
        v-if="source.kind === 'video'"
        variant="ghost"
        size="icon-xs"
        :class="live() ? 'bg-accent text-foreground' : 'text-muted-foreground'"
        :aria-pressed="live()"
        :title="
          live() ? 'Wird live gesendet' : 'Live senden statt nur aufnehmen'
        "
        :aria-label="`${source.label} live senden`"
        :disabled="locked || source.changing"
        @click="showLive"
        ><Radio aria-hidden="true"
      /></Button>
      <Button
        variant="ghost"
        size="icon-xs"
        class="text-muted-foreground"
        :disabled="locked || source.changing"
        :aria-label="`${source.label} entfernen`"
        title="Entfernen"
        @click="remove"
        ><X aria-hidden="true"
      /></Button>
    </div>
  </div>
</template>
