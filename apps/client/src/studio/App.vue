<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { useMediaQuery } from "@vueuse/core";
import { Settings, Users, X } from "@lucide/vue";
import { Button } from "@/ui/components/button";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
} from "@/ui/components/sheet";
import {
  Sidebar,
  SidebarInset,
  SidebarProvider,
} from "@/ui/components/sidebar";
import StatusBadge from "@/ui/patterns/StatusBadge.vue";
import DownloadButton from "./DownloadButton.vue";
import InviteButton from "./InviteButton.vue";
import LibraryView from "./LibraryView.vue";
import LobbyView from "./LobbyView.vue";
import RoomPanel from "./RoomPanel.vue";
import SetupPanel from "./SetupPanel.vue";
import StorageGate from "./StorageGate.vue";
import StudioView from "./StudioView.vue";
import UploadStatus from "./UploadStatus.vue";
import { studio } from "./state";

const tab = ref<"studio" | "library">("studio");
const sidebarKey = "localtake-sidebar-collapsed";
const sidebarOpen = ref(true);
try {
  sidebarOpen.value = localStorage.getItem(sidebarKey) !== "true";
} catch {
  /* Optional view state. */
}
watch(sidebarOpen, (open) => {
  try {
    if (open) localStorage.removeItem(sidebarKey);
    else localStorage.setItem(sidebarKey, "true");
  } catch {
    /* Optional view state. */
  }
});
const mobile = useMediaQuery("(max-width: 768px)");
const wide = useMediaQuery("(min-width: 1280px)");
const roomOpen = ref(false);
watch(wide, (value) => value && (roomOpen.value = false));
const inRoom = computed(() => !!studio.value.room.credentials);
// In the room the stage gets the full width; settings open on demand.
// Lobby and studio show what is needed; settings open on demand.
watch(inRoom, () => (sidebarOpen.value = false), { immediate: true });
let settingsInvoker: HTMLElement | null = null;
const openSettings = (setOpenMobile: (open: boolean) => void) => {
  settingsInvoker = document.activeElement as HTMLElement | null;
  if (window.matchMedia("(max-width: 768px)").matches) setOpenMobile(true);
  else {
    sidebarOpen.value = true;
    void nextTick(() =>
      document
        .querySelector<HTMLElement>(
          "#setup button:enabled, #setup input:enabled",
        )
        ?.focus(),
    );
  }
};
const restoreSettingsFocus = (event: Event) => {
  if (settingsInvoker?.isConnected) event.preventDefault();
  settingsInvoker?.focus();
  settingsInvoker = null;
};
// Chat arriving while the room panel is out of view marks the panel button.
const seen = ref(0);
watch(
  [() => studio.value.chat.length, wide, roomOpen],
  ([count, visible, open]) => {
    if (visible || open) seen.value = count;
  },
  { immediate: true },
);
const unread = computed(() => studio.value.chat.length > seen.value);
const locked = computed(() => {
  const s = studio.value;
  return Boolean(
    s.recording || s.pendingStart || s.groupActive || s.storageChoosing,
  );
});
// The archive is rescanned after every recording and received upload.
function navigateTabs(event: KeyboardEvent) {
  const views = ["studio", "library"] as const;
  let next: (typeof views)[number];
  if (event.key === "Home") next = "studio";
  else if (event.key === "End") next = "library";
  else if (event.key === "ArrowLeft" || event.key === "ArrowRight")
    next = views[1 - views.indexOf(tab.value)]!;
  else return;
  event.preventDefault();
  tab.value = next;
  document.getElementById(`tab-${next}`)?.focus();
}
const sessionCount = () => studio.value.currentSession?.participants.length;
const dismissNotice = () => {
  studio.value.notice = "";
  studio.value.changed();
};
const tabClass =
  "-mb-px flex items-center gap-1.5 border-b-2 border-transparent px-3 text-sm font-medium text-muted-foreground outline-none transition-colors hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring/50 aria-selected:border-foreground aria-selected:text-foreground";
</script>

<template>
  <SidebarProvider
    v-slot="{ openMobile, setOpenMobile, toggleSidebar }"
    v-model:open="sidebarOpen"
    :style="{ '--sidebar-width': '20rem' }"
  >
    <Sidebar
      id="setup"
      aria-label="Einstellungen"
      @close-auto-focus="restoreSettingsFocus"
    >
      <SetupPanel :locked="locked" />
    </Sidebar>
    <SidebarInset class="h-svh min-w-0 overflow-hidden">
      <header
        class="flex h-[calc(3rem+env(safe-area-inset-top))] shrink-0 items-center gap-2 border-b bg-background pt-[env(safe-area-inset-top)] pr-[max(0.75rem,env(safe-area-inset-right))] pl-[max(0.75rem,env(safe-area-inset-left))] md:pr-4 md:pl-4"
      >
        <span
          v-if="!sidebarOpen || mobile"
          class="px-1 text-sm font-semibold tracking-tight max-sm:hidden"
          >LocalTake</span
        >
        <nav
          role="tablist"
          aria-label="Ansicht"
          class="flex h-full items-stretch"
          @keydown="navigateTabs"
        >
          <button
            id="tab-studio"
            role="tab"
            aria-controls="panel-studio"
            :tabindex="tab === 'studio' ? 0 : -1"
            :aria-selected="tab === 'studio'"
            :class="tabClass"
            @click="tab = 'studio'"
          >
            Studio
          </button>
          <button
            id="tab-library"
            role="tab"
            aria-controls="panel-library"
            :tabindex="tab === 'library' ? 0 : -1"
            :aria-selected="tab === 'library'"
            :class="tabClass"
            @click="tab = 'library'"
          >
            Aufnahmen
            <span
              v-if="sessionCount()"
              class="rounded-full bg-muted px-1.5 text-xs tabular-nums"
              :title="`${sessionCount()} Teilnehmer in der aktuellen Sitzung`"
              >{{ sessionCount() }}</span
            >
          </button>
        </nav>
        <div class="flex-1" />
        <StatusBadge
          v-if="inRoom && !studio.room.connected"
          label="Getrennt"
          tone="bad"
        />
        <InviteButton v-if="studio.isHost" />
        <DownloadButton v-if="!inRoom" />
        <Button
          variant="ghost"
          size="sm"
          aria-controls="setup"
          aria-label="Einstellungen"
          :aria-expanded="mobile ? openMobile : sidebarOpen"
          @click="
            (mobile ? openMobile : sidebarOpen)
              ? toggleSidebar()
              : openSettings(setOpenMobile)
          "
          ><Settings aria-hidden="true" /><span class="max-sm:hidden"
            >Einstellungen</span
          ></Button
        >
        <Button
          v-if="inRoom && !wide"
          variant="ghost"
          size="icon-sm"
          class="relative"
          aria-label="Teilnehmer und Chat"
          @click="roomOpen = true"
        >
          <Users aria-hidden="true" />
          <span
            v-if="unread"
            class="absolute top-1.5 right-1.5 size-2 rounded-full bg-foreground"
            aria-label="Neue Nachrichten"
          />
        </Button>
      </header>
      <UploadStatus />
      <p
        v-if="studio.store?.cleanupWarning"
        role="status"
        class="shrink-0 border-b bg-muted/50 px-4 py-2 text-sm text-muted-foreground [overflow-wrap:anywhere]"
      >
        {{ studio.store.cleanupWarning }}
      </p>
      <div
        v-if="studio.error"
        role="alert"
        class="flex shrink-0 items-start gap-3 border-b bg-destructive/5 px-4 py-2 text-sm text-destructive"
      >
        <p class="min-w-0 flex-1 whitespace-pre-line [overflow-wrap:anywhere]">
          {{ studio.error }}
        </p>
        <Button
          variant="ghost"
          size="icon-xs"
          aria-label="Fehlermeldung schließen"
          @click="studio.clearError()"
          ><X aria-hidden="true"
        /></Button>
      </div>
      <div
        v-if="studio.notice"
        role="status"
        class="flex shrink-0 items-start gap-3 border-b bg-muted/50 px-4 py-2 text-sm text-muted-foreground"
      >
        <p class="min-w-0 flex-1 [overflow-wrap:anywhere]">
          {{ studio.notice }}
        </p>
        <Button
          variant="ghost"
          size="icon-xs"
          aria-label="Hinweis schließen"
          @click="dismissNotice"
          ><X aria-hidden="true"
        /></Button>
      </div>
      <div class="flex min-h-0 flex-1">
        <div class="flex min-w-0 flex-1 flex-col overflow-y-auto">
          <!-- Stays mounted: remote audio plays through the studio's video elements. -->
          <div
            v-show="tab === 'studio'"
            id="panel-studio"
            role="tabpanel"
            aria-labelledby="tab-studio"
            class="flex min-h-0 flex-1 flex-col"
          >
            <LobbyView
              v-if="tab === 'studio' && !inRoom"
              @settings="openSettings(setOpenMobile)"
            />
            <StudioView
              v-show="inRoom"
              :active-view="tab === 'studio' && inRoom"
              @settings="openSettings(setOpenMobile)"
            />
          </div>
          <div
            v-show="tab === 'library'"
            id="panel-library"
            role="tabpanel"
            aria-labelledby="tab-library"
          >
            <LibraryView v-if="tab === 'library'" :locked="locked" />
          </div>
        </div>
        <aside
          v-if="inRoom && wide"
          class="w-72 shrink-0 border-l"
          aria-label="Teilnehmer und Chat"
        >
          <RoomPanel />
        </aside>
      </div>
    </SidebarInset>
    <Sheet v-model:open="roomOpen">
      <SheetContent side="right" class="w-80 gap-0 p-0">
        <SheetHeader class="sr-only">
          <SheetTitle>Raum</SheetTitle>
          <SheetDescription>Teilnehmer und Chat</SheetDescription>
        </SheetHeader>
        <RoomPanel />
      </SheetContent>
    </Sheet>
    <StorageGate />
  </SidebarProvider>
</template>
