<script setup lang="ts">
// Take markers A/B/C (Paul 04.12.): names and shortcuts per device, same
// rules as the native client. A and B always; C optional, off by default.
import { ref, watch } from "vue";
import { Button } from "@/ui/components/button";
import { Input } from "@/ui/components/input";
import { Label } from "@/ui/components/label";
import { Switch } from "@/ui/components/switch";
import { KINDS, type MarkerSettings } from "../core/markers.js";
import { studio } from "./state";

const copy = (s: MarkerSettings): MarkerSettings => ({
  markers: s.markers.map((m) => ({ ...m })) as MarkerSettings["markers"],
  cEnabled: s.cEnabled,
});
const draft = ref(copy(studio.value.markers));
const error = ref("");
const saved = ref(false);
watch(
  () => studio.value.markers,
  (value) => (draft.value = copy(value)),
);
const save = () => {
  try {
    studio.value.saveMarkerSettings(copy(draft.value));
    error.value = "";
    saved.value = true;
    setTimeout(() => (saved.value = false), 2000);
  } catch (e) {
    error.value = (e as Error).message;
  }
};
</script>

<template>
  <div class="flex flex-col gap-2">
    <p class="text-xs text-muted-foreground">
      Marker setzen während der Aufnahme eine Zeitmarke für alle; sie werden mit
      den Originalen gespeichert und exportiert. Taste: ein Zeichen, optional
      mit Strg, Alt oder Umschalt (z. B. „S“ oder „Strg+K“).
    </p>
    <template v-for="(marker, index) in draft.markers" :key="index">
      <Label
        v-if="index === 2"
        class="justify-between py-1 font-normal"
      >
        Marker C verwenden
        <Switch v-model="draft.cEnabled" />
      </Label>
      <div class="flex items-center gap-2">
        <span class="w-4 text-sm font-semibold">{{ KINDS[index] }}</span>
        <Input
          v-model="marker.name"
          :aria-label="`Name von Marker ${KINDS[index]}`"
          placeholder="Name"
          :maxlength="40"
          :disabled="index === 2 && !draft.cEnabled"
        />
        <Input
          v-model="marker.key"
          class="w-24"
          :aria-label="`Taste von Marker ${KINDS[index]}`"
          placeholder="Taste"
          :disabled="index === 2 && !draft.cEnabled"
        />
      </div>
    </template>
    <p v-if="error" class="text-xs text-destructive" role="alert">
      {{ error }}
    </p>
    <Button variant="outline" size="sm" @click="save">
      {{ saved ? "Gespeichert" : "Marker speichern" }}
    </Button>
  </div>
</template>
