// Take markers A/B/C (Paul 04.12.), same rules as the native client: names
// and shortcuts per device (localStorage), defaults A "Schnitt" on S,
// B "Interessant" on I, C optional and off. Fixed studio keys: M, V, 1, 2.
import type { TakeMarker } from "../../../../packages/protocol/src/index.js";

export type MarkerKind = "A" | "B" | "C";
export const KINDS: MarkerKind[] = ["A", "B", "C"];
export type MarkerSetting = { name: string; key: string };
export type MarkerSettings = {
  markers: [MarkerSetting, MarkerSetting, MarkerSetting];
  cEnabled: boolean;
};
const RESERVED = ["M", "V", "1", "2"];
const STORAGE = "localtake-markers";

export const defaultMarkers = (): MarkerSettings => ({
  markers: [
    { name: "Schnitt", key: "S" },
    { name: "Interessant", key: "I" },
    { name: "Marker C", key: "C" },
  ],
  cEnabled: false,
});

export const markerEnabled = (s: MarkerSettings, index: number) =>
  index < 2 || (index === 2 && s.cEnabled);

const canonical = (key: string, ctrl: boolean, alt: boolean, shift: boolean) =>
  (ctrl ? "Strg+" : "") +
  (alt ? "Alt+" : "") +
  (shift ? "Umschalt+" : "") +
  key.toUpperCase();

/** "s", "strg+k", "Ctrl + Shift + 3" → "S", "Strg+K", "Strg+Umschalt+3". */
export function parseKey(input: string): string {
  const text = input.trim();
  if (!text) return "";
  const parts = text.split("+").map((p) => p.trim());
  const key = parts.pop() ?? "";
  if ([...key].length !== 1 || /\s/.test(key))
    throw new Error("Genau eine Taste angeben, z. B. „S“ oder „Strg+K“.");
  let ctrl = false,
    alt = false,
    shift = false;
  for (const modifier of parts) {
    const m = modifier.toLowerCase();
    if (["strg", "ctrl", "control"].includes(m)) ctrl = true;
    else if (["alt", "option"].includes(m)) alt = true;
    else if (["umschalt", "shift"].includes(m)) shift = true;
    else
      throw new Error(
        `Unbekannte Zusatztaste „${modifier}“ (Strg, Alt, Umschalt).`,
      );
  }
  return canonical(key, ctrl, alt, shift);
}

/** Normalized and checked settings, or an error naming the marker. */
export function validateMarkers(input: MarkerSettings): MarkerSettings {
  const used: string[] = [];
  const markers = input.markers.map((marker, index) => {
    const label = KINDS[index];
    const name = [...marker.name.trim()]
      .filter((c) => c >= " ")
      .join("");
    if (!name || [...name].length > 40)
      throw new Error(`Marker ${label}: Name mit 1 bis 40 Zeichen angeben.`);
    let key: string;
    try {
      key = parseKey(marker.key);
    } catch (error) {
      throw new Error(`Marker ${label}: ${(error as Error).message}`);
    }
    if (key && markerEnabled(input, index)) {
      if (RESERVED.includes(key))
        throw new Error(
          `Marker ${label}: Taste ${key} ist schon belegt (M Mikrofon, V Kamera, 1/2 Ansicht).`,
        );
      if (used.includes(key))
        throw new Error(`Marker ${label}: Taste ${key} ist doppelt vergeben.`);
      used.push(key);
    }
    return { name, key };
  }) as MarkerSettings["markers"];
  return { markers, cEnabled: input.cEnabled };
}

export function loadMarkers(storage: Storage = localStorage): MarkerSettings {
  try {
    const parsed = JSON.parse(storage.getItem(STORAGE) ?? "null");
    if (parsed && Array.isArray(parsed.markers) && parsed.markers.length === 3)
      return validateMarkers({
        markers: parsed.markers.map((m: MarkerSetting) => ({
          name: String(m?.name ?? ""),
          key: String(m?.key ?? ""),
        })),
        cEnabled: !!parsed.cEnabled,
      } as MarkerSettings);
  } catch {
    // Fall back to the defaults below.
  }
  return defaultMarkers();
}
export function saveMarkers(
  settings: MarkerSettings,
  storage: Storage = localStorage,
): MarkerSettings {
  const valid = validateMarkers(settings);
  storage.setItem(STORAGE, JSON.stringify(valid));
  return valid;
}

/** The marker index a key press triggers. Shift alone on a letter only
 * changed its case. */
export function matchMarkerKey(
  settings: MarkerSettings,
  event: Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "shiftKey">,
): number | undefined {
  if ([...event.key].length !== 1) return undefined;
  const letter = /\p{L}/u.test(event.key);
  const shift = event.shiftKey && !(letter && !event.ctrlKey && !event.altKey);
  const pressed = canonical(event.key, event.ctrlKey, event.altKey, shift);
  const index = settings.markers.findIndex(
    (m, i) => markerEnabled(settings, i) && m.key === pressed,
  );
  return index < 0 ? undefined : index;
}

const clock = (seconds: number) => {
  const s = Math.max(0, Math.round(seconds));
  const mm = String(Math.floor(s / 60) % 60).padStart(2, "0");
  const ss = String(s % 60).padStart(2, "0");
  return s >= 3600
    ? `${Math.floor(s / 3600)}:${mm}:${ss}`
    : `${Math.floor(s / 60)}:${ss}`;
};
/** "0:12 Schnitt · 1:05 Interessant", deduplicated by marker id. */
export function markerSummary(markers: readonly TakeMarker[]): string {
  const seen = new Set<string>();
  return markers
    .filter((m) => !seen.has(m.id) && !!seen.add(m.id))
    .sort((a, b) => a.seconds - b.seconds)
    .map((m) => `${clock(m.seconds)} ${m.name || `Marker ${m.kind}`}`)
    .join(" · ");
}
