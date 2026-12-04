<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import {
  Check,
  FolderOpen,
  HardDrive,
  LogOut,
  Plus,
  RotateCw,
  Users,
} from "@lucide/vue";
import { profiles } from "../capture/manager.js";
import { Button } from "@/ui/components/button";
import { Input } from "@/ui/components/input";
import { Label } from "@/ui/components/label";
import { Switch } from "@/ui/components/switch";
import {
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarHeader,
} from "@/ui/components/sidebar";
import OptionSelect from "@/ui/patterns/OptionSelect.vue";
import Disclosure from "@/ui/patterns/Disclosure.vue";
import type { Quality } from "../capture/manager.js";
import { BROWSER_STORAGE_ENABLED } from "../storage/selection.js";
import MissingSource from "./MissingSource.vue";
import SourceRow from "./SourceRow.vue";
import MarkerSettings from "./MarkerSettings.vue";
import ThemeMenu from "./ThemeMenu.vue";
import DiagnosticsPanel from "./DiagnosticsPanel.vue";
import { act, bytes, studio } from "./state";

const props = defineProps<{ locked: boolean }>();
const dev = import.meta.env.DEV;
// Until a folder is granted no default devices are opened yet.
const has = (kind: "video" | "audio") =>
  !studio.value.store ||
  studio.value.capture.sources.some((s) => s.kind === kind);
const sourceKinds = ["video", "audio", "screen"] as const;
const deviceGroups = [
  { kind: "audio", label: "Audio", extra: "Weiteres Mikrofon" },
  { kind: "video", label: "Video", extra: "Weitere Kamera" },
  { kind: "screen", label: "Bildschirm", extra: "" },
] as const;
const sourceLocked = computed(
  () => props.locked || studio.value.sourcesChanging,
);
const outputs = computed(() => {
  const current = studio.value.output.device;
  const devices = studio.value.devices.filter(
    (device) =>
      device.kind === "audiooutput" &&
      device.deviceId &&
      device.deviceId !== "default",
  );
  return current &&
    !devices.some((device) => device.deviceId === current.deviceId)
    ? [...devices, current]
    : devices;
});
const setOutput = (id: string) => {
  const selected = id
    ? outputs.value.find((device) => device.deviceId === id)
    : null;
  if (selected !== undefined) act(() => studio.value.output.select(selected));
};
const sourcesOf = (kind: (typeof sourceKinds)[number]) =>
  studio.value.capture.sources.filter((source) => source.kind === kind);
const diagnostic = ref("");
const levels = ref<Record<string, number>>({});
const timer = setInterval(
  () => (levels.value = studio.value.capture.levels()),
  150,
);
onBeforeUnmount(() => clearInterval(timer));
const storageBusy = computed(
  () => props.locked || studio.value.probing || !!studio.value.busy,
);
const browserStatus = computed(() => studio.value.browserStorage);
const qualityLabels: Record<Quality, string> = {
  "720": "720p",
  "1080": "1080p",
  "2160": "4K",
};
const qualityText = (quality: Quality) =>
  `${qualityLabels[quality]} · ${profiles[quality].bitrate / 1e6} Mbit/s`;
const setQuality = (value: string) =>
  act(() => studio.value.setQuality(value as Quality));
const hostName = () =>
  studio.value.room.state?.peers.find((p) => p.role === "host")?.name ||
  "dem Host";
const setRecordScreen = (value: boolean) => {
  studio.value.recordScreen = value;
  studio.value.invalidate();
};
const openDiagnostic = (name: string) => {
  const folder = studio.value.testFolders.find((f) => f.name === name);
  if (folder) act(() => studio.value.useDiagnostic(folder));
  diagnostic.value = "";
};
const addSynthetic = () =>
  act(async () => {
    studio.value.invalidate();
    await studio.value.capture.synthetic();
  });
</script>

<template>
  <SidebarHeader class="h-12 justify-center border-b">
    <p class="px-2 text-sm font-semibold tracking-tight">LocalTake</p>
  </SidebarHeader>
  <SidebarContent class="gap-0">
    <SidebarGroup>
      <SidebarGroupLabel>Raum</SidebarGroupLabel>
      <SidebarGroupContent class="flex flex-col gap-2 px-2">
        <Input
          aria-label="Dein Name"
          placeholder="Dein Name"
          :model-value="studio.name"
          :disabled="studio.room.connected"
          :maxlength="60"
          @update:model-value="studio.setName(String($event))"
        />
        <Input
          v-if="!studio.invite && !studio.room.connected"
          aria-label="Raumname"
          placeholder="Raumname"
          :model-value="studio.roomName"
          :maxlength="60"
          @update:model-value="
            studio.roomName = String($event);
            studio.changed();
          "
        />
        <p v-if="studio.room.state?.name" class="px-1 text-sm font-medium">
          {{ studio.room.state.name }}
        </p>
        <template v-if="!studio.room.connected">
          <Button
            v-if="studio.invite"
            class="w-full"
            @click="act(() => studio.joinRoom())"
            ><Users aria-hidden="true" />Studio betreten</Button
          >
          <Button
            v-else
            variant="outline"
            class="w-full"
            @click="act(() => studio.createRoom())"
            ><Plus aria-hidden="true" />Raum erstellen</Button
          >
        </template>
        <Button
          v-if="studio.room.credentials"
          variant="ghost"
          size="sm"
          class="w-full text-muted-foreground"
          @click="act(() => studio.leave())"
          ><LogOut aria-hidden="true" />Verlassen</Button
        >
      </SidebarGroupContent>
    </SidebarGroup>

    <!-- Same sections as the native settings: Audio, Video, Bildschirm, Aufnahme. -->
    <SidebarGroup v-for="group in deviceGroups" :key="group.kind">
      <SidebarGroupLabel>{{ group.label }}</SidebarGroupLabel>
      <SidebarGroupContent class="flex flex-col gap-2 px-2">
        <MissingSource
          v-if="group.kind !== 'screen' && !has(group.kind)"
          :kind="group.kind"
          :locked="sourceLocked"
        />
        <SourceRow
          v-for="source in sourcesOf(group.kind)"
          :key="source.slotId || source.id"
          :source="source"
          :level="levels[source.id] || 0"
          :locked="sourceLocked"
        />
        <Button
          v-if="group.kind !== 'screen' && has(group.kind)"
          variant="outline"
          size="sm"
          :disabled="sourceLocked"
          @click="act(() => studio.addExtra(group.kind as 'audio' | 'video'))"
          ><Plus aria-hidden="true" />{{ group.extra }}</Button
        >
        <template v-if="group.kind === 'audio'">
          <Label for="playback-output">Audioausgabe</Label>
          <OptionSelect
            v-if="studio.output.supported"
            id="playback-output"
            :model-value="studio.output.device?.deviceId ?? ''"
            :disabled="studio.output.busy"
            @update:model-value="setOutput"
          >
            <option value="">Systemstandard</option>
            <option
              v-for="(device, index) in outputs"
              :key="device.deviceId"
              :value="device.deviceId"
            >
              {{ device.label || `Ausgabegerät ${index + 1}` }}
            </option>
          </OptionSelect>
          <p v-else class="text-xs text-muted-foreground">
            Systemstandard des Browsers
          </p>
          <Button
            v-if="studio.output.canPick"
            variant="outline"
            size="sm"
            :disabled="studio.output.busy"
            @click="act(() => studio.output.select('pick'))"
            >Ausgabegerät freigeben</Button
          >
          <p
            v-if="studio.output.error"
            role="status"
            class="text-xs text-destructive"
          >
            {{ studio.output.error }}
          </p>
        </template>
        <Label
          v-if="group.kind === 'screen'"
          class="justify-between py-1 font-normal"
        >
          Bildschirm mit aufnehmen
          <Switch
            :model-value="studio.recordScreen"
            :disabled="locked"
            @update:model-value="setRecordScreen"
          />
        </Label>
      </SidebarGroupContent>
    </SidebarGroup>

    <SidebarGroup>
      <SidebarGroupLabel>Aufnahme</SidebarGroupLabel>
      <SidebarGroupContent class="flex flex-col gap-2 px-2">
        <OptionSelect
          v-if="!studio.room.state || studio.isHost"
          aria-label="Aufnahmequalität"
          class="w-full"
          :model-value="studio.quality"
          :disabled="!studio.qualityEditable"
          @update:model-value="setQuality"
        >
          <option
            v-for="q in ['720', '1080', '2160'] as const"
            :key="q"
            :value="q"
          >
            {{ qualityText(q) }}{{ studio.room.state ? " · für alle" : "" }}
          </option>
        </OptionSelect>
        <p v-else class="px-1 text-xs text-muted-foreground">
          Aufnahmequalität {{ qualityText(studio.quality) }}, festgelegt von
          {{ hostName() }}.
        </p>
        <p
          class="text-xs"
          :class="
            studio.readinessError ? 'text-destructive' : 'text-muted-foreground'
          "
          role="status"
        >
          {{ studio.readinessReason }}
        </p>
        <!-- Opt-out only: on by default after a passed check (Paul 30.11.). -->
        <Label class="justify-between py-1 font-normal">
          Mich aufnehmen
          <Switch
            :model-value="!studio.optedOut"
            :disabled="locked"
            @update:model-value="act(() => studio.arm($event))"
          />
        </Label>
        <Button
          v-if="studio.store"
          variant="outline"
          size="sm"
          :disabled="locked || !studio.canRetryProbe"
          @click="act(() => studio.retryProbe())"
        >
          <RotateCw
            :class="studio.probing ? 'animate-spin' : ''"
            aria-hidden="true"
          />
          {{ studio.probing ? "Prüfung läuft …" : "Erneut prüfen" }}
        </Button>
        <p v-if="studio.room.state" class="text-xs text-muted-foreground">
          {{
            studio.isDestination
              ? "Nach jeder Aufnahme senden die Gäste ihre Originale automatisch an diesen PC."
              : `Deine Originale werden nach jeder Aufnahme automatisch an ${hostName()} gesendet.`
          }}
        </p>
      </SidebarGroupContent>
    </SidebarGroup>
    <SidebarGroup>
      <SidebarGroupLabel>Aufnahmeordner</SidebarGroupLabel>
      <SidebarGroupContent class="flex flex-col gap-2 px-2">
        <Button
          variant="outline"
          class="w-full justify-start"
          :disabled="storageBusy || !studio.folderSupported"
          :title="
            studio.storageKind === 'folder' && studio.store
              ? 'Anderen Aufnahmeordner wählen'
              : undefined
          "
          @click="act(() => studio.folder())"
        >
          <FolderOpen aria-hidden="true" />
          <span class="min-w-0 flex-1 truncate text-left">{{
            studio.storageKind === "folder" && studio.store
              ? studio.store.root.name
              : "Ordner wählen"
          }}</span>
          <Check
            v-if="studio.storageKind === 'folder' && studio.store"
            aria-label="Aktiv"
          />
        </Button>
        <template v-if="BROWSER_STORAGE_ENABLED">
          <Button
            variant="outline"
            class="w-full justify-start"
            :disabled="storageBusy || !studio.browserStorageSupported"
            @click="act(() => studio.useBrowserStorage())"
          >
            <HardDrive aria-hidden="true" />
            <span class="min-w-0 flex-1 truncate text-left">Im Browser</span>
            <Check v-if="studio.storageKind === 'browser'" aria-label="Aktiv" />
          </Button>
          <div
            v-if="studio.storageKind === 'browser'"
            class="flex flex-col gap-1 text-xs text-muted-foreground"
            aria-live="polite"
          >
            <p
              v-if="browserStatus?.quota != null && browserStatus.usage != null"
            >
              {{
                bytes(Math.max(0, browserStatus.quota - browserStatus.usage))
              }}
              frei · {{ bytes(browserStatus.usage) }} belegt
            </p>
            <p
              v-if="browserStatus?.persistent === false"
              class="text-destructive"
            >
              Kein Löschschutz – Aufnahmen nach dem Export herunterladen.
            </p>
            <p v-else-if="browserStatus?.persistent !== true">
              Löschschutz unbekannt
            </p>
            <Button
              v-if="browserStatus?.persistent !== true"
              variant="ghost"
              size="sm"
              :disabled="storageBusy"
              @click="act(() => studio.protectBrowserStorage())"
              >Löschschutz anfragen</Button
            >
          </div>
        </template>
        <p v-if="studio.testStorage" class="text-xs text-destructive">
          Diagnoseablage – nur für Tests
        </p>
        <Disclosure v-if="studio.store" title="Erweitert: Dateien im Ordner" class="text-xs text-muted-foreground">
          Prüfdateien: temp · ausstehende Originale: local · fertige Spuren:
          Raum/Aufnahme.
          <template v-if="studio.store.cleanupPaused">
            Automatisches Löschen ist pausiert; die lokalen Dateien bleiben
            erhalten.
          </template>
          <template v-else>
            Ausstehende und unvollständige Originale bleiben bis zur gesicherten
            Übernahme erhalten. Vollständige Originale werden erst nach
            bestätigter Übertragung oder geprüftem Export aufgeräumt.
          </template>
        </Disclosure>
      </SidebarGroupContent>
    </SidebarGroup>
    <SidebarGroup>
      <SidebarGroupLabel>Marker</SidebarGroupLabel>
      <SidebarGroupContent class="px-2">
        <MarkerSettings />
      </SidebarGroupContent>
    </SidebarGroup>

  </SidebarContent>
  <SidebarFooter class="border-t">
    <div class="flex items-center justify-between gap-2 px-2">
      <span class="text-xs text-muted-foreground"
        >Darstellung und Diagnose</span
      >
      <div class="flex items-center gap-1">
        <ThemeMenu /><DiagnosticsPanel />
      </div>
    </div>
  </SidebarFooter>
  <SidebarFooter v-if="dev" class="border-t">
    <Disclosure title="Diagnose" class="px-2 py-1">
      <div class="flex flex-col gap-1">
        <Button
          variant="ghost"
          size="sm"
          class="justify-start"
          :disabled="locked"
          @click="addSynthetic"
          >2 Testkameras + 2 Testmikrofone</Button
        >
        <Button
          variant="ghost"
          size="sm"
          class="justify-start"
          :disabled="locked"
          @click="act(() => studio.diagnosticStorage())"
          >Temporäre Testablage</Button
        >
        <OptionSelect
          v-if="studio.testFolders.length"
          v-model="diagnostic"
          aria-label="Vorige Testablage"
          placeholder="Vorige Testablage …"
          :disabled="locked"
          @update:model-value="openDiagnostic"
        >
          <option v-for="f in studio.testFolders" :key="f.name" :value="f.name">
            {{ f.name }}
          </option>
        </OptionSelect>
      </div>
    </Disclosure>
  </SidebarFooter>
</template>
