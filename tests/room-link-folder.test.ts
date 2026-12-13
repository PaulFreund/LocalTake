import { afterEach, expect, it, vi } from "vitest";
import { StudioRuntime } from "../apps/client/src/core/runtime.js";

vi.hoisted(() => {
  vi.stubGlobal("window", { addEventListener: () => {} });
  vi.stubGlobal("document", { addEventListener: () => {}, hidden: false });
  vi.stubGlobal("navigator", {
    userAgent: "unit-test",
    mediaDevices: {
      addEventListener: () => {},
      enumerateDevices: async () => [],
    },
    storage: {
      getDirectory: async () => {
        throw new Error("No browser storage in unit test");
      },
    },
  });
  vi.stubGlobal("localStorage", { getItem: () => null, setItem: () => {} });
  vi.stubGlobal("location", {
    origin: "http://localhost",
    pathname: "/",
    hash: "",
  });
  // Keep the module's UI singleton inert; only the fixture below runs.
  vi.stubGlobal("setInterval", () => 0);
});
afterEach(() => vi.unstubAllGlobals());

// Paul 01.12.: a room link opened while the remembered recording folder has
// lost its browser permission must lead to the start page, not into a room
// that is blocked by the folder dialog.
function opened(folderGranted: boolean) {
  vi.stubGlobal("location", {
    origin: "http://localhost",
    pathname: "/join",
    hash: "#invite=invitation-token",
  });
  const studio = Object.create(StudioRuntime.prototype) as StudioRuntime;
  const room = {
    credentials: null,
    state: null,
    cancelPendingJoin: vi.fn(),
    accept: vi.fn(async () => {}),
    join: vi.fn(async () => {}),
  };
  Object.assign(studio, {
    room,
    name: "Gast",
    invite: "",
    notice: "",
    error: "",
    store: folderGranted ? {} : null,
    directoryToReconnect: folderGranted ? null : { name: "Takes" },
    storageRestored: Promise.resolve(),
    restoringRoomLink: null,
    roomAccessRevision: 0,
    roomLinkPending: false,
    recording: null,
    pendingStart: false,
    archiveWriting: false,
    busy: "",
    storageChoosing: false,
    resetRoomContext: vi.fn(),
    updateRoomLink: vi.fn(),
    changed: vi.fn(),
    report: vi.fn(),
  });
  const restore = () =>
    (
      studio as unknown as { restoreLinkedRoom(): Promise<void> }
    ).restoreLinkedRoom();
  return { studio, room, restore };
}

it("opens the start page with the invitation when the folder needs permission again", async () => {
  const f = opened(false);
  await f.restore();
  expect(f.room.accept).not.toHaveBeenCalled();
  expect(f.room.join).not.toHaveBeenCalled();
  expect(f.studio.invite).toBe("invitation-token");
  expect(f.studio.notice).toContain("„Takes“");
  expect(f.studio.error).toBe("");
});

it("keeps an unfamiliar invitation pending even when the remembered folder is granted", async () => {
  const f = opened(true);
  await f.restore();
  expect(f.room.accept).not.toHaveBeenCalled();
  expect(f.studio.invite).toBe("invitation-token");
  await f.studio.joinRoom();
  expect(f.room.accept).toHaveBeenCalledWith(
    "invitation-token",
    "Gast",
    undefined,
  );
});

it("keeps a new invitation in the current tab pending until the guest joins explicitly", async () => {
  const f = opened(true);
  const onRoomLinkChange = f.studio as unknown as { onRoomLinkChange(): void };
  onRoomLinkChange.onRoomLinkChange();
  await f.restore();
  expect(f.studio.invite).toBe("invitation-token");
  expect(f.room.accept).not.toHaveBeenCalled();
  expect(f.room.join).not.toHaveBeenCalled();
  await f.studio.joinRoom();
  expect(f.room.accept).toHaveBeenCalledOnce();
});

it("waits for the folder check before deciding", async () => {
  const f = opened(true);
  let settle!: () => void;
  Object.assign(f.studio, {
    store: null,
    storageRestored: new Promise<void>((resolve) => (settle = resolve)),
  });
  const pending = f.restore();
  await Promise.resolve();
  expect(f.room.accept).not.toHaveBeenCalled();
  // The check finds the folder without permission.
  Object.assign(f.studio, { directoryToReconnect: { name: "Takes" } });
  settle();
  await pending;
  expect(f.room.accept).not.toHaveBeenCalled();
  expect(f.studio.invite).toBe("invitation-token");
});

it("releases display capture before opening a new room session", async () => {
  const { studio, room } = opened(true);
  const stopScreenShare = vi.fn();
  const create = vi.fn(async () => {});
  Object.assign(room, { leave: vi.fn(), create });
  Object.assign(studio, {
    roomName: "Teststudio",
    capture: { stopScreenShare },
    mesh: { close: vi.fn() },
    transfer: { transfers: new Map() },
    refreshSync: vi.fn(async () => {}),
  });
  Reflect.deleteProperty(studio, "resetRoomContext");
  await studio.createRoom();
  expect(stopScreenShare).toHaveBeenCalledBefore(create);
});

it("releases display capture on confirmed departure and retains it during the confirmation", async () => {
  const { studio, room } = opened(true);
  const stopScreenShare = vi.fn();
  const leave = vi.fn();
  Object.assign(room, { leave });
  Object.assign(studio, {
    capture: { stopScreenShare },
    mesh: { close: vi.fn() },
    stopProbe: vi.fn(async () => {}),
    refreshSync: vi.fn(async () => {}),
  });
  Object.defineProperty(studio, "uploadPending", { value: true });
  vi.stubGlobal("localStorage", { removeItem: vi.fn() });
  vi.stubGlobal("history", { replaceState: vi.fn() });
  await studio.leave();
  expect(leave).not.toHaveBeenCalled();
  expect(stopScreenShare).not.toHaveBeenCalled();
  await studio.leave(true);
  expect(leave).toHaveBeenCalledOnce();
  expect(stopScreenShare).toHaveBeenCalledOnce();
});
