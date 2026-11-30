<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { Button } from "@/ui/components/button";
import {
  ScreenPreviewPainter,
  SCREEN_PREVIEW_INTERVAL_MS,
  previewSize,
  type ScreenPreviewSource,
} from "../export/screen-preview-color.js";
import { claimScreenPreview } from "./screen-preview-owner.js";

const props = defineProps<{
  url: string;
  name: string;
  source: ScreenPreviewSource;
  locked: boolean;
}>();
const video = ref<HTMLVideoElement>(),
  canvas = ref<HTMLCanvasElement>(),
  container = ref<HTMLElement>();
const playing = ref(false),
  position = ref(0),
  duration = ref(0),
  error = ref("");
const size = computed(() => previewSize(props.source));
let painter = new ScreenPreviewPainter(props.source),
  timer: ReturnType<typeof setTimeout> | undefined;
let alive = true,
  visible = true,
  inFlight = false,
  redraw = false,
  action = 0,
  lastPaint = -Infinity,
  releaseOwner: (() => void) | undefined,
  observer: IntersectionObserver | undefined;
const time = (seconds: number) =>
  `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, "0")}`;
const allowed = () => alive && visible && !document.hidden && !props.locked;
function pause() {
  action++;
  clearTimeout(timer);
  timer = undefined;
  painter.stop();
  playing.value = false;
  video.value?.pause();
  releaseOwner?.();
  releaseOwner = undefined;
}
async function paint(force = false) {
  const element = video.value;
  if (force) lastPaint = -Infinity;
  if (inFlight) {
    if (force) redraw = true;
    return;
  }
  if (
    !element ||
    !canvas.value ||
    !allowed() ||
    inFlight ||
    element.readyState < 2 ||
    !element.videoWidth ||
    !element.videoHeight ||
    element.getVideoPlaybackQuality().totalVideoFrames === 0 ||
    performance.now() - lastPaint < SCREEN_PREVIEW_INTERVAL_MS
  )
    return;
  inFlight = true;
  lastPaint = performance.now();
  try {
    await painter.paint(new VideoFrame(element), (image) => {
      if (!allowed() || !canvas.value) return;
      const ctx = canvas.value.getContext("2d", { colorSpace: "srgb" });
      if (!ctx) throw Error("Vorschau nicht verfügbar.");
      ctx.putImageData(
        new ImageData(image.pixels, image.width, image.height, {
          colorSpace: "srgb",
        }),
        0,
        0,
      );
    });
  } catch (cause) {
    error.value =
      cause instanceof Error ? cause.message : "Vorschau nicht verfügbar.";
    pause();
  } finally {
    inFlight = false;
    if (redraw) {
      redraw = false;
      if (allowed()) void paint(true);
    }
  }
}
async function tick() {
  timer = undefined;
  if (!allowed() || !playing.value) return;
  await paint();
  if (allowed() && playing.value)
    timer = setTimeout(tick, SCREEN_PREVIEW_INTERVAL_MS);
}
async function play() {
  const element = video.value;
  if (!element || !allowed()) return;
  error.value = "";
  const requested = ++action;
  releaseOwner = claimScreenPreview(pause);
  try {
    if (element.ended) element.currentTime = 0;
    await element.play();
    if (requested !== action) return;
    if (!allowed()) {
      pause();
      return;
    }
    playing.value = true;
    void tick();
  } catch {
    if (!alive || requested !== action) return;
    error.value =
      "Vorschau konnte nicht gestartet werden. Die Datei kann weiterhin heruntergeladen werden.";
    pause();
  }
}
function seek(event: Event) {
  const value = Number((event.target as HTMLInputElement).value);
  if (!video.value || !allowed() || !Number.isFinite(value)) return;
  painter.stop();
  lastPaint = -Infinity;
  video.value.currentTime = Math.max(0, Math.min(duration.value, value));
}
function metadata() {
  const value = video.value?.duration;
  duration.value = value && Number.isFinite(value) ? value : 0;
}
function visibility() {
  if (!allowed()) pause();
}
watch(() => props.locked, visibility);
watch(
  () => [props.source.width, props.source.height],
  () => {
    pause();
    painter = new ScreenPreviewPainter(props.source);
  },
);
watch(
  () => props.url,
  () => {
    pause();
    error.value = "";
    position.value = 0;
    duration.value = 0;
    lastPaint = -Infinity;
  },
);
onMounted(() => {
  document.addEventListener("visibilitychange", visibility);
  if (typeof IntersectionObserver !== "undefined" && container.value) {
    observer = new IntersectionObserver(([entry]) => {
      visible = entry.isIntersecting;
      visibility();
    });
    observer.observe(container.value);
  }
});
onBeforeUnmount(() => {
  alive = false;
  pause();
  observer?.disconnect();
  document.removeEventListener("visibilitychange", visibility);
  video.value?.removeAttribute("src");
  video.value?.load();
});
</script>

<template>
  <div
    ref="container"
    class="flex flex-col gap-2"
    :aria-label="`Bildschirmvorschau ${name}`"
  >
    <p class="text-xs text-muted-foreground">
      Bildschirmvorschau · bis 5 Bilder/s. Download in Originalqualität.
    </p>
    <video
      ref="video"
      :src="url"
      muted
      playsinline
      preload="metadata"
      class="sr-only"
      aria-hidden="true"
      tabindex="-1"
      @loadedmetadata="metadata"
      @durationchange="metadata"
      @loadeddata="paint(true)"
      @seeked="paint(true)"
      @timeupdate="position = video?.currentTime ?? 0"
      @ended="pause"
      @pause="pause"
      @error="
        error =
          'Vorschau nicht verfügbar. Die Datei kann weiterhin heruntergeladen werden.';
        pause();
      "
    />
    <canvas
      ref="canvas"
      :width="size.width"
      :height="size.height"
      :aria-label="`Vorschau von ${name}`"
      role="img"
      class="max-h-56 w-full rounded-md bg-neutral-950 object-contain"
    />
    <div class="flex items-center gap-3">
      <Button
        variant="outline"
        size="sm"
        :disabled="locked"
        :aria-label="
          playing
            ? 'Bildschirmvorschau pausieren'
            : 'Bildschirmvorschau abspielen'
        "
        @click="playing ? pause() : play()"
        >{{ playing ? "Pause" : "Abspielen" }}</Button
      >
      <input
        type="range"
        min="0"
        :max="duration || 0"
        step="0.1"
        :value="position"
        :disabled="locked || !duration"
        :aria-label="`Position in ${name}`"
        class="min-w-0 flex-1"
        @change="seek"
      />
      <span class="text-xs text-muted-foreground tabular-nums"
        >{{ time(position) }} / {{ time(duration) }}</span
      >
    </div>
    <p v-if="error" role="status" class="text-sm text-muted-foreground">
      {{ error }}
    </p>
  </div>
</template>
