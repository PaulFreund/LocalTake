<script setup lang="ts">
import { Download } from "@lucide/vue";
import { computed, onMounted, ref } from "vue";
import { Button } from "@/ui/components/button";
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/ui/components/popover";
import {
  type DownloadManifest,
  detectOs,
  downloadUrl,
  parseManifest,
  sizeText,
  suggested,
} from "../core/downloads";

// Hidden until the server actually publishes packages.
const manifest = ref<DownloadManifest>();
onMounted(async () => {
  try {
    const response = await fetch("/downloads/manifest.json", {
      cache: "no-store",
    });
    if (response.ok) manifest.value = parseManifest(await response.json());
  } catch {
    /* No packages published: no button. */
  }
});
const os = detectOs(
  navigator.userAgent,
  (navigator as Navigator & { userAgentData?: { platform?: string } })
    .userAgentData?.platform || navigator.platform,
  navigator.maxTouchPoints,
);
const primary = computed(() =>
  manifest.value ? suggested(manifest.value, os) : undefined,
);
const others = computed(
  () => manifest.value?.packages.filter((p) => p !== primary.value) ?? [],
);
</script>

<template>
  <Popover v-if="manifest">
    <PopoverTrigger as-child>
      <Button variant="ghost" size="sm"
        ><Download aria-hidden="true" /><span class="max-sm:sr-only"
          >App laden</span
        ></Button
      >
    </PopoverTrigger>
    <PopoverContent align="end" class="flex w-80 flex-col gap-3">
      <p class="text-sm font-medium">
        LocalTake als App
        <span class="font-normal text-muted-foreground"
          >· Version {{ manifest.release }}</span
        >
      </p>
      <template v-if="primary">
        <Button as-child class="h-auto flex-col items-start gap-0.5 py-2">
          <a :href="downloadUrl(primary)" :download="primary.file">
            <span>Für {{ primary.label }} herunterladen</span>
            <span class="text-xs font-normal opacity-80"
              >{{ primary.arch }} · {{ sizeText(primary.bytes) }}</span
            >
          </a>
        </Button>
        <p class="text-xs text-muted-foreground">{{ primary.note }}</p>
      </template>
      <p v-else class="text-xs text-muted-foreground">
        Für dieses Gerät ist hier keine App verfügbar. Du kannst im Browser
        teilnehmen.
      </p>
      <div class="flex flex-col gap-1">
        <p class="text-xs text-muted-foreground">
          {{ primary ? "Andere Systeme" : "Verfügbare Apps" }}
        </p>
        <a
          v-for="p in others"
          :key="p.file"
          :href="downloadUrl(p)"
          :download="p.file"
          :title="p.note"
          class="flex items-baseline justify-between gap-2 rounded-md px-2 py-1.5 text-sm hover:bg-muted"
        >
          <span
            >{{ p.label }}
            <span class="text-xs text-muted-foreground">{{
              p.arch
            }}</span></span
          >
          <span class="shrink-0 text-xs text-muted-foreground tabular-nums">{{
            sizeText(p.bytes)
          }}</span>
        </a>
      </div>
    </PopoverContent>
  </Popover>
</template>
