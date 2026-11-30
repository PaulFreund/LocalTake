import type { Inventory } from "../../../../packages/protocol/src/index.js";

// Explicit catalog profile. Missing profile retains the original locale-based
// JSON.stringify contract used by existing catalogs and transfer receipts.
export const canonicalInventoryProfile = "json-canonical-ordinal-v1" as const;
export type InventoryFingerprintProfile = typeof canonicalInventoryProfile;
export const canonicalFingerprintBytes = 256 * 1024 * 1024;
const maxValues = 4_000_000;
const maxDepth = 32;
const canonicalId =
  /^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/;
const loneSurrogate = /[\uD800-\uDFFF]/u;
const ordinal = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);

export function inventoryFingerprintJson(
  inventory: Inventory,
  profile?: InventoryFingerprintProfile,
): string {
  if (profile !== undefined && profile !== canonicalInventoryProfile)
    throw new Error("Unbekanntes Inventarfingerprintprofil.");
  const compare = profile
    ? ordinal
    : (a: string, b: string) => a.localeCompare(b);
  if (profile) {
    const ids = [
      ...inventory.tracks.map((t) => t.epochId),
      ...inventory.segments.flatMap((s) => [s.trackId, s.epochId]),
    ];
    if (ids.some((id) => !canonicalId.test(id)))
      throw new Error("Sortier-IDs außerhalb des Inventarfingerprintprofils.");
  }
  const value = {
    recording: inventory.recording,
    tracks: inventory.tracks
      .slice()
      .sort((a, b) => compare(a.epochId, b.epochId)),
    segments: inventory.segments
      .slice()
      .sort((a, b) =>
        compare(
          `${a.trackId}/${a.epochId}/${a.sequence}`,
          `${b.trackId}/${b.epochId}/${b.sequence}`,
        ),
      ),
    complete: inventory.complete,
    issues: inventory.issues,
    warnings: inventory.warnings ?? [],
  };
  if (!profile) return JSON.stringify(value);

  // Canonical JSON for parsed inventory values: every object's own keys use
  // UTF-16 code-unit order (including integer-looking keys). Arrays keep order.
  // Primitive serialization uses JavaScript's finite binary64/Unicode rules.
  // This is a named LocalTake profile, not a general RFC8785 validator.
  const parts: string[] = [];
  let units = 0,
    values = 0;
  const emit = (text: string) => {
    units += text.length;
    if (units > canonicalFingerprintBytes)
      throw new Error("Inventarfingerprint überschreitet das Prüfbudget.");
    parts.push(text);
  };
  const string = (text: string) => {
    if (loneSurrogate.test(text))
      throw new Error("Ungültige Unicode-Zeichen im Inventarfingerprint.");
    emit(JSON.stringify(text));
  };
  const visit = (item: unknown, depth: number): void => {
    if (++values > maxValues || depth > maxDepth)
      throw new Error("Inventarfingerprint überschreitet das Prüfbudget.");
    if (item === null) {
      emit("null");
      return;
    }
    if (typeof item === "string") {
      string(item);
      return;
    }
    if (typeof item === "boolean") {
      emit(String(item));
      return;
    }
    if (typeof item === "number") {
      if (!Number.isFinite(item))
        throw new Error("Nicht endliche Zahl im Inventarfingerprint.");
      emit(JSON.stringify(item));
      return;
    }
    if (Array.isArray(item)) {
      if (item.length > maxValues)
        throw new Error("Inventarfingerprint überschreitet das Prüfbudget.");
      emit("[");
      for (let i = 0; i < item.length; i++) {
        if (i) emit(",");
        visit(item[i] === undefined ? null : item[i], depth + 1);
      }
      emit("]");
      return;
    }
    if (
      typeof item !== "object" ||
      (Object.getPrototypeOf(item) !== Object.prototype &&
        Object.getPrototypeOf(item) !== null)
    )
      throw new Error("Nicht unterstützter Wert im Inventarfingerprint.");
    const entries = item as Record<string, unknown>;
    const keys = Object.keys(entries);
    if (keys.length > maxValues)
      throw new Error("Inventarfingerprint überschreitet das Prüfbudget.");
    keys.sort();
    emit("{");
    let first = true;
    for (const key of keys) {
      if (entries[key] === undefined) continue;
      if (!first) emit(",");
      first = false;
      string(key);
      emit(":");
      visit(entries[key], depth + 1);
    }
    emit("}");
  };
  visit(value, 0);
  return parts.join("");
}
