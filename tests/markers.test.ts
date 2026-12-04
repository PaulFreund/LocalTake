import { expect, it } from "vitest";
import {
  defaultMarkers,
  loadMarkers,
  markerSummary,
  matchMarkerKey,
  parseKey,
  saveMarkers,
  validateMarkers,
} from "../apps/client/src/core/markers.js";

class MemoryStorage {
  data = new Map<string, string>();
  getItem(key: string) {
    return this.data.get(key) ?? null;
  }
  setItem(key: string, value: string) {
    this.data.set(key, value);
  }
}

it("parses shortcuts, rejects reserved and duplicate keys, keeps C optional", () => {
  expect(parseKey(" strg + k ")).toBe("Strg+K");
  expect(parseKey("ctrl+shift+3")).toBe("Strg+Umschalt+3");
  expect(parseKey("")).toBe("");
  expect(() => parseKey("SS")).toThrow();
  expect(() => parseKey("Hyper+K")).toThrow();
  const d = defaultMarkers();
  expect(validateMarkers(d)).toEqual(d);
  const reserved = defaultMarkers();
  reserved.markers[1].key = "m";
  expect(() => validateMarkers(reserved)).toThrow(/schon belegt/);
  const twice = defaultMarkers();
  twice.markers[1].key = "s";
  expect(() => validateMarkers(twice)).toThrow(/doppelt/);
  const c = defaultMarkers();
  c.markers[2].key = "S";
  expect(() => validateMarkers(c)).not.toThrow();
  c.cEnabled = true;
  expect(() => validateMarkers(c)).toThrow();
});

it("matches key presses like the native client", () => {
  const d = defaultMarkers();
  const key = (key: string, mods: Partial<KeyboardEvent> = {}) =>
    matchMarkerKey(d, { key, ctrlKey: false, altKey: false, shiftKey: false, ...mods });
  expect(key("s")).toBe(0);
  expect(key("I", { shiftKey: true })).toBe(1);
  expect(key("s", { ctrlKey: true })).toBeUndefined();
  expect(key("c")).toBeUndefined();
  expect(key("m")).toBeUndefined();
});

it("stores settings per device and falls back to defaults", () => {
  const storage = new MemoryStorage() as unknown as Storage;
  expect(loadMarkers(storage)).toEqual(defaultMarkers());
  const s = defaultMarkers();
  s.markers[0].name = "Cut";
  s.cEnabled = true;
  saveMarkers(s, storage);
  expect(loadMarkers(storage)).toEqual(s);
  storage.setItem("localtake-markers", "{broken");
  expect(loadMarkers(storage)).toEqual(defaultMarkers());
});

it("summarizes markers sorted and deduplicated", () => {
  const by = crypto.randomUUID();
  const id = crypto.randomUUID();
  expect(
    markerSummary([
      { id: crypto.randomUUID(), kind: "B", name: "Interessant", seconds: 65.4, by },
      { id, kind: "A", name: "Schnitt", seconds: 12, by },
      { id, kind: "A", name: "Schnitt", seconds: 12, by },
      { id: crypto.randomUUID(), kind: "C", seconds: 3725, by },
    ]),
  ).toBe("0:12 Schnitt · 1:05 Interessant · 1:02:05 Marker C");
});
