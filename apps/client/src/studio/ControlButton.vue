<script setup lang="ts">
import { useId } from "vue";
// One pattern for the whole control bar, matching the native studio: icon over
// a short label. "off" marks a muted or paused source in red; the optional
// menu slot adds the device arrow at the top right.
defineProps<{
  label: string;
  description?: string;
  off?: boolean;
  danger?: boolean;
  record?: boolean;
  active?: boolean;
  disabled?: boolean;
  ariaBusy?: boolean;
}>();
const descriptionId = useId();
// The click event is passed on: as a menu trigger (Ansicht) reka-ui reads
// event.button; without it the menu never opened (Paul 01.12.).
defineEmits<{ click: [event: MouseEvent] }>();
</script>

<template>
  <div class="relative">
    <button
      type="button"
      class="flex h-15 w-16 flex-col items-center justify-center gap-1 rounded-xl text-[11px] transition-colors outline-none focus-visible:ring-3 focus-visible:ring-ring/50 disabled:pointer-events-none disabled:opacity-40"
      :class="
        record
          ? 'w-22 bg-red-600 text-white hover:bg-red-500'
          : off
            ? 'bg-red-500/20 text-red-400 hover:bg-red-500/30'
            : danger
              ? 'text-red-500 hover:bg-accent'
              : active
                ? 'bg-accent text-foreground'
                : 'text-muted-foreground hover:bg-accent hover:text-foreground'
      "
      :aria-label="label"
      :aria-describedby="description ? descriptionId : undefined"
      :aria-busy="ariaBusy"
      :title="description || label"
      :aria-pressed="off || active ? true : undefined"
      :disabled="disabled"
      @click="$emit('click', $event)"
    >
      <span class="flex size-6 items-center justify-center [&_svg]:size-5.5">
        <slot />
      </span>
      <span class="max-w-full truncate px-0.5">{{ label }}</span>
    </button>
    <span v-if="description" :id="descriptionId" class="sr-only">{{
      description
    }}</span>
    <div class="absolute -top-1 -right-1">
      <slot name="menu" />
    </div>
  </div>
</template>
