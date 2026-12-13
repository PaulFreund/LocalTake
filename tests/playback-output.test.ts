import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { PlaybackOutput } from "../apps/client/src/live/output.js";

const headset = { deviceId: "usb", label: "USB Headset" };
class Player {
  sinkId = "";
  denied = "";
  async setSinkId(id: string) {
    if (this.denied && id === this.denied)
      throw new DOMException("Denied", "NotAllowedError");
    this.sinkId = id;
  }
  attach(output: PlaybackOutput) {
    return output.attach(this as unknown as HTMLMediaElement);
  }
}

beforeEach(() => {
  vi.stubGlobal("HTMLMediaElement", Player);
  vi.stubGlobal("document", { createElement: () => new Player() });
});
afterEach(() => vi.unstubAllGlobals());

it("keeps the system default initially and routes both existing and new players", async () => {
  const output = new PlaybackOutput(() => {});
  const first = new Player();
  await first.attach(output).ready;
  expect(first.sinkId).toBe("");
  await output.select(headset);
  const second = new Player();
  await second.attach(output).ready;
  expect([first.sinkId, second.sinkId]).toEqual(["usb", "usb"]);
  await output.select(null);
  expect([first.sinkId, second.sinkId]).toEqual(["", ""]);
});

it("restores the prior choice after denied routing and falls back when a device is removed", async () => {
  const output = new PlaybackOutput(() => {});
  const first = new Player();
  const second = new Player();
  await first.attach(output).ready;
  await second.attach(output).ready;
  await output.select(headset);
  second.denied = "bt";
  await output.select({ deviceId: "bt", label: "Bluetooth" });
  expect(output.device).toEqual(headset);
  expect(output.error).toContain("Denied");
  expect([first.sinkId, second.sinkId]).toEqual(["usb", "usb"]);
  await output.checkInventory([]);
  expect(output.device).toBeNull();
  expect(output.error).toContain("nicht mehr verfügbar");
  expect([first.sinkId, second.sinkId]).toEqual(["", ""]);
});

it("rejects a lobby test when its selected output cannot be applied", async () => {
  const output = new PlaybackOutput(() => {});
  const live = new Player();
  await live.attach(output).ready;
  await output.select(headset);
  const test = new Player();
  test.denied = headset.deviceId;
  const attachment = output.attach(test as unknown as HTMLMediaElement, true);
  await expect(attachment.ready).rejects.toThrow("Denied");
  attachment.detach();
  expect(live.sinkId).toBe(headset.deviceId);
  expect(output.device).toEqual(headset);
});
