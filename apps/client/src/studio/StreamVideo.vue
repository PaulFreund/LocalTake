<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from "vue";
import { Volume2 } from "@lucide/vue";
import { Button } from "@/ui/components/button";
import { act, studio } from "./state";

const props = defineProps<{
  stream: MediaStream | null;
  muted?: boolean;
  remote?: boolean;
  /** Keeps the element playing (remote audio) while the picture is off. */
  hidden?: boolean;
  /** View only: crop to the tile instead of showing the whole picture. */
  fill?: boolean;
}>();
const video = ref<HTMLVideoElement>();
const blocked = ref(false);
let routeReady: Promise<void> | undefined;
watch(video, (element, _, cleanup) => {
  routeReady = undefined;
  if (!element || !props.remote) return;
  const route = studio.value.output.attach(element);
  routeReady = route.ready;
  cleanup(route.detach);
});
watch(
  [video, () => props.stream],
  async ([element, stream], _, cleanup) => {
    if (!element) return;
    let active = true;
    cleanup(() => {
      active = false;
    });
    await routeReady;
    if (!active) return;
    element.srcObject = stream;
    if (!stream) {
      blocked.value = false;
      return;
    }
    try {
      await element.play();
      if (active) blocked.value = false;
    } catch {
      if (active) blocked.value = true;
    }
  },
  { immediate: true },
);
onBeforeUnmount(() => {
  if (video.value) video.value.srcObject = null;
});
const unblock = () =>
  act(async () => {
    await video.value?.play();
    blocked.value = false;
  });
</script>

<template>
  <video
    ref="video"
    autoplay
    playsinline
    :muted="muted"
    class="absolute inset-0 size-full"
    :class="[fill ? 'object-cover' : 'object-contain', { 'opacity-0': hidden }]"
  />
  <Button
    v-if="blocked && !muted"
    size="sm"
    variant="secondary"
    class="absolute top-1/2 left-1/2 -translate-1/2"
    @click="unblock"
    ><Volume2 aria-hidden="true" />Ton aktivieren</Button
  >
</template>
