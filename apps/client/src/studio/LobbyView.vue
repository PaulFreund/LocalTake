<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import {
  Check,
  FolderOpen,
  LogIn,
  Plus,
  Settings,
  TriangleAlert,
  VideoOff,
  Volume2,
} from "@lucide/vue";
import { profiles } from "../capture/manager.js";
import type { Quality } from "../capture/manager.js";
import { Button } from "@/ui/components/button";
import { Input } from "@/ui/components/input";
import { Label } from "@/ui/components/label";
import OptionSelect from "@/ui/patterns/OptionSelect.vue";
import MissingSource from "./MissingSource.vue";
import SourceRow from "./SourceRow.vue";
import StreamVideo from "./StreamVideo.vue";
import { act, studio } from "./state";

// Lobby before the room: one card in the order of the native client and the
// reference: room, name, recording folder, camera, microphone, consent, join.
// The folder comes before the devices because the browser opens them only
// after a writable folder exists.
defineEmits<{ settings: [] }>();
const levels = ref<Record<string, number>>({});
// Sample every 50 ms and show each 150 ms window's peak, so short sounds
// and syllables are not missed between two readings.
let peaks: Record<string, number> = {};
let ticks = 0;
const timer = setInterval(() => {
  for (const [id, value] of Object.entries(studio.value.capture.levels()))
    peaks[id] = Math.max(peaks[id] ?? 0, value);
  if (++ticks % 3) return;
  levels.value = peaks;
  peaks = {};
}, 50);
onBeforeUnmount(() => clearInterval(timer));
const joining = ref(false);
const testing = ref(false);
const speakerError = ref("");
const outputName = computed(
  () => studio.value.output.device?.label || "Systemstandard",
);
let stopSpeaker: (() => void) | undefined;
onBeforeUnmount(() => stopSpeaker?.());
watch(
  () => studio.value.output.busy,
  (busy) => {
    if (busy) stopSpeaker?.();
  },
);
const testSpeaker = async () => {
  if (testing.value) return;
  testing.value = true;
  speakerError.value = "";
  let context: AudioContext | undefined;
  const player = document.createElement("audio");
  const cancelled = new AbortController();
  const cancel = () => {
    player.muted = true;
    player.pause();
    cancelled.abort(new Error("Ausgabegerät wurde gewechselt."));
  };
  stopSpeaker = cancel;
  navigator.mediaDevices?.addEventListener("devicechange", cancel);
  const output = studio.value.output;
  const revision = output.selectionRevision;
  const route = output.attach(player, true);
  try {
    context = new AudioContext();
    const stream = context.createMediaStreamDestination();
    player.srcObject = stream.stream;
    const resumed = context.resume();
    await Promise.all([route.ready, resumed]);
    cancelled.signal.throwIfAborted();
    if (revision !== output.selectionRevision)
      throw new Error("Ausgabegerät wurde gewechselt.");
    const tone = context.createOscillator();
    const gain = context.createGain();
    gain.gain.setValueAtTime(0.0001, context.currentTime);
    gain.gain.exponentialRampToValueAtTime(0.2, context.currentTime + 0.05);
    gain.gain.setValueAtTime(0.2, context.currentTime + 0.75);
    gain.gain.exponentialRampToValueAtTime(0.0001, context.currentTime + 0.9);
    tone.frequency.setValueAtTime(440, context.currentTime);
    tone.frequency.setValueAtTime(660, context.currentTime + 0.45);
    tone.connect(gain).connect(stream);
    const ended = new Promise<void>((resolve) => {
      tone.onended = () => resolve();
      cancelled.signal.addEventListener("abort", () => resolve(), {
        once: true,
      });
    });
    tone.start();
    tone.stop(context.currentTime + 0.95);
    await player.play();
    await ended;
    cancelled.signal.throwIfAborted();
  } catch (error) {
    speakerError.value =
      error instanceof Error
        ? error.message
        : "Testton konnte nicht abgespielt werden.";
  } finally {
    stopSpeaker = undefined;
    navigator.mediaDevices?.removeEventListener("devicechange", cancel);
    route.detach();
    player.pause();
    player.srcObject = null;
    if (context) await context.close();
    testing.value = false;
  }
};
const camera = computed(() =>
  studio.value.capture.sources.find(
    (s) => s.id === studio.value.capture.selectedCamera,
  ),
);
const sourcesOf = (kind: "video" | "audio") =>
  studio.value.capture.sources.filter((s) => s.kind === kind);
const locked = () =>
  Boolean(studio.value.storageChoosing || studio.value.sourcesChanging);
const qualityText = (quality: Quality) =>
  `${{ "720": "720p", "1080": "1080p", "2160": "4K" }[quality]} · ${profiles[quality].bitrate / 1e6} Mbit/s`;
// Join is never blocked by devices or consent; missing parts are named.
const missing = () => {
  const s = studio.value;
  if (!s.name.trim()) return "Name fehlt.";
  if (!s.hasRoomLink && !s.roomName.trim()) return "Raumname fehlt.";
  return "";
};
const notes = () => {
  const s = studio.value;
  const list: string[] = [];
  if (!s.store) list.push("Ohne Aufnahmeordner kannst du nicht aufnehmen.");
  else if (!s.sources.length)
    list.push("Ohne Kamera und Mikrofon wirst du nicht aufgenommen.");
  return list;
};
const enter = () =>
  act(async () => {
    joining.value = true;
    try {
      if (studio.value.hasRoomLink) await studio.value.joinRoom();
      else await studio.value.createRoom();
    } finally {
      joining.value = false;
    }
  });
</script>

<template>
  <section
    class="flex min-h-0 flex-1 justify-center overflow-y-auto p-3 sm:p-6"
    aria-label="Lobby"
  >
    <div
      class="grid h-fit w-full max-w-5xl gap-6 rounded-2xl border bg-card p-4 sm:p-6 md:grid-cols-[minmax(0,1fr)_24rem]"
    >
      <!-- Left: the picture once a camera is open; nothing is opened without a folder. -->
      <div class="flex flex-col gap-3">
        <div
          class="relative overflow-hidden rounded-xl bg-neutral-950"
          :class="camera ? 'aspect-video' : 'h-32'"
        >
          <StreamVideo
            v-if="camera"
            :stream="camera.stream"
            muted
            :hidden="studio.capture.camMuted"
          />
          <div
            v-else
            class="absolute inset-0 flex items-center gap-4 px-5 text-neutral-300"
          >
            <span
              class="grid size-14 shrink-0 place-items-center rounded-full bg-neutral-800"
              ><VideoOff class="size-6" aria-hidden="true"
            /></span>
            <span class="flex flex-col gap-1 text-sm">
              <span class="font-medium text-neutral-100"
                >Keine Kamera offen</span
              >
              <span class="text-xs text-neutral-400">{{
                studio.store
                  ? "Kamera rechts wählen."
                  : "Die Kamera öffnet sich, sobald ein Aufnahmeordner gewählt ist."
              }}</span>
            </span>
          </div>
          <span
            v-if="camera"
            class="absolute bottom-3 left-3 rounded-full bg-black/60 px-2 py-0.5 text-xs text-white"
            >{{ studio.name || "Du" }} · {{ camera.settings.height }}p</span
          >
        </div>
      </div>

      <!-- Right: the steps in order. -->
      <form class="flex flex-col gap-4" @submit.prevent="enter">
        <div>
          <h1 class="text-xl font-semibold">Geräte prüfen</h1>
          <dl
            v-if="studio.invite"
            class="mt-1 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-xs text-muted-foreground"
          >
            <dt>Teilnehmen</dt>
            <dd>Im Browser möglich</dd>
            <dt>Lokal aufnehmen</dt>
            <dd>
              {{
                studio.folderSupported
                  ? "Mit freigegebenem Ordner"
                  : "In der installierten App"
              }}
            </dd>
            <dt>Originale empfangen</dt>
            <dd>
              {{
                studio.folderSupported
                  ? "Als Host mit freigegebenem Ordner"
                  : "Als Host in der installierten App"
              }}
            </dd>
          </dl>
          <p
            v-if="studio.browserRecordingBudget"
            class="mt-1 text-xs text-muted-foreground"
          >
            {{ studio.browserRecordingBudget }}
          </p>
        </div>

        <div class="flex flex-col gap-1.5">
          <Label for="lobby-name">Dein Name</Label>
          <Input
            id="lobby-name"
            autocomplete="nickname"
            placeholder="Name für die Teilnehmerliste"
            :maxlength="60"
            :model-value="studio.name"
            @update:model-value="studio.setName(String($event))"
          />
        </div>
        <div v-if="!studio.hasRoomLink" class="flex flex-col gap-1.5">
          <Label for="lobby-room">Raumname</Label>
          <Input
            id="lobby-room"
            placeholder="z. B. Folge 12"
            :maxlength="60"
            :model-value="studio.roomName"
            @update:model-value="
              studio.roomName = String($event);
              studio.changed();
            "
          />
        </div>

        <!-- Recording folder -->
        <div
          class="flex items-center gap-3 rounded-lg border px-3 py-2"
          :class="studio.store ? '' : 'border-amber-500/40 bg-amber-500/10'"
        >
          <FolderOpen
            class="size-5 shrink-0"
            :class="studio.store ? 'text-muted-foreground' : 'text-amber-500'"
            aria-hidden="true"
          />
          <div class="min-w-0 flex-1">
            <p class="text-xs text-muted-foreground">Aufnahmeordner</p>
            <p
              class="truncate text-sm"
              :class="{ 'text-amber-500': !studio.store }"
            >
              {{
                studio.store
                  ? studio.storageKind === "folder"
                    ? studio.store.root.name
                    : "Testablage"
                  : studio.directoryToReconnect
                    ? `„${studio.directoryToReconnect.name}“ – Zugriff erneut erlauben`
                    : studio.storageRestoring
                      ? "Wird geprüft …"
                      : "Noch nicht gewählt"
              }}
            </p>
          </div>
          <Check
            v-if="studio.store"
            class="size-4 text-emerald-500"
            aria-label="Gewählt"
          />
          <!-- A remembered folder whose permission lapsed: grant it again
               here (needs this click) or choose another one. -->
          <Button
            v-if="studio.directoryToReconnect && !studio.store"
            type="button"
            size="sm"
            variant="ghost"
            :disabled="
              studio.storageChoosing || !!studio.busy || !studio.folderSupported
            "
            @click="act(() => studio.folder())"
            >Anderer</Button
          >
          <Button
            type="button"
            size="sm"
            :variant="studio.store ? 'ghost' : 'default'"
            :disabled="
              studio.storageChoosing ||
              studio.storageRestoring ||
              !!studio.busy ||
              (!studio.folderSupported && !studio.directoryToReconnect)
            "
            @click="
              act(() =>
                studio.directoryToReconnect && !studio.store
                  ? studio.reconnectFolder()
                  : studio.folder(),
              )
            "
            >{{
              studio.store
                ? "Ändern"
                : studio.directoryToReconnect
                  ? "Erneut freigeben"
                  : "Ordner wählen"
            }}</Button
          >
        </div>
        <p
          v-if="!studio.folderSupported"
          class="text-sm text-destructive"
          role="alert"
        >
          Dieser Browser bietet keine Ordnerfreigabe an. Bitte Desktop-Chrome
          oder Edge verwenden.
        </p>

        <!-- Devices: open only with a folder (no camera is opened before). -->
        <div v-if="studio.store" class="flex flex-col gap-2">
          <template v-for="kind in ['video', 'audio'] as const" :key="kind">
            <MissingSource
              v-if="!sourcesOf(kind).length"
              :kind="kind"
              :locked="locked()"
            />
            <SourceRow
              v-for="source in sourcesOf(kind)"
              :key="source.slotId || source.id"
              :source="source"
              :level="levels[source.id] || 0"
              :locked="locked()"
            />
          </template>
          <OptionSelect
            v-if="!studio.hasRoomLink"
            aria-label="Aufnahmequalität"
            class="w-full"
            :model-value="studio.quality"
            :disabled="!studio.qualityEditable"
            @update:model-value="
              act(() => studio.setQuality($event as Quality))
            "
          >
            <option
              v-for="q in ['720', '1080', '2160'] as const"
              :key="q"
              :value="q"
            >
              Aufnahmequalität {{ qualityText(q) }}
            </option>
          </OptionSelect>
          <!-- Paul 30.11.: no separate consent switch; joining with checked
               devices is it. Opting out stays in the settings. -->
          <div class="flex flex-col gap-0.5 rounded-lg border px-3 py-2">
            <span class="text-sm">{{
              studio.optedOut
                ? "Du wirst nicht aufgenommen."
                : "Du wirst aufgenommen, sobald der Host startet."
            }}</span>
            <span
              class="text-xs"
              :class="
                studio.readinessError
                  ? 'text-destructive'
                  : 'text-muted-foreground'
              "
              role="status"
              >{{ studio.readinessReason }}</span
            >
          </div>
        </div>

        <ul
          v-if="notes().length"
          class="flex flex-col gap-1 text-sm text-amber-500"
        >
          <li v-for="note in notes()" :key="note" class="flex gap-2">
            <TriangleAlert
              class="mt-0.5 size-4 shrink-0"
              aria-hidden="true"
            />{{ note }}
          </li>
        </ul>
        <Button
          type="submit"
          size="lg"
          :disabled="!!missing() || joining || !!studio.busy"
        >
          <LogIn aria-hidden="true" />{{
            joining
              ? "Beitritt läuft …"
              : studio.hasRoomLink
                ? "Studio betreten"
                : "Raum erstellen"
          }}
        </Button>
        <p v-if="missing()" class="-mt-2 text-sm text-muted-foreground">
          {{ missing() }}
        </p>
        <div class="flex flex-wrap gap-1">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            :disabled="testing || studio.output.busy"
            @click="testSpeaker"
            ><Volume2 aria-hidden="true" />{{
              testing
                ? "Testton läuft …"
                : `Lautsprecher testen · ${outputName}`
            }}</Button
          >
          <p v-if="speakerError" role="status" class="text-sm text-destructive">
            {{ speakerError }}
          </p>
          <Button
            v-if="studio.store"
            type="button"
            variant="ghost"
            size="sm"
            :disabled="locked()"
            @click="act(() => studio.addExtra('video'))"
            ><Plus aria-hidden="true" />Weitere Kamera</Button
          >
          <Button
            v-if="studio.store"
            type="button"
            variant="ghost"
            size="sm"
            :disabled="locked()"
            @click="act(() => studio.addExtra('audio'))"
            ><Plus aria-hidden="true" />Weiteres Mikrofon</Button
          >
          <Button
            type="button"
            variant="ghost"
            size="sm"
            @click="$emit('settings')"
            ><Settings aria-hidden="true" />Alle Einstellungen</Button
          >
        </div>
      </form>
    </div>
  </section>
</template>
