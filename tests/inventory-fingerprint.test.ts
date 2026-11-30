import { afterEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import {
  inventoryFingerprintJson,
  canonicalInventoryProfile,
} from "../apps/client/src/storage/inventory-fingerprint.js";
import {
  canonicalInventoryProfile as storeProfile,
  inventoryFingerprint,
  LocalStore,
  directory,
  type Catalog,
} from "../apps/client/src/storage/store.js";
import { takePath } from "../apps/client/src/storage/layout.js";
import {
  inventorySchema,
  type Inventory,
} from "../packages/protocol/src/index.js";
import { MemoryDirectory } from "./helpers/memory-files.js";
const vectors = JSON.parse(
  readFileSync(
    "packages/native-core/testdata/web-canonical-fingerprint-vectors.json",
    "utf8",
  ),
) as {
  vectors: { name: string; raw: string; preimage: string; sha256: string }[];
  welshOrder: string[];
  ordinalOrder: string[];
};
afterEach(() => vi.restoreAllMocks());
describe("explicit canonical catalog fingerprint", () => {
  it("matches independent Node vectors with UTF16 keys, numeric keys, duplicate JSON keys and finite number rounding", async () => {
    expect(storeProfile).toBe(canonicalInventoryProfile);
    for (const v of vectors.vectors) {
      const i = JSON.parse(v.raw).inventory;
      expect(
        inventoryFingerprintJson(i, canonicalInventoryProfile),
        v.name,
      ).toBe(v.preimage);
      expect(
        await inventoryFingerprint(i, canonicalInventoryProfile),
        v.name,
      ).toBe(v.sha256);
    }
    expect(vectors.vectors.at(-1)!.sha256).toBe(vectors.vectors.at(-2)!.sha256);
  });
  it("uses no ambient comparator while Welsh legacy collation gives a different track ordering", async () => {
    expect(vectors.welshOrder).not.toEqual(vectors.ordinalOrder);
    const v = vectors.vectors.at(-1)!,
      i = JSON.parse(v.raw).inventory;
    const spy = vi
      .spyOn(String.prototype, "localeCompare")
      .mockImplementation(() => {
        throw new Error("ambient comparator used");
      });
    let actual: string;
    try {
      actual = await inventoryFingerprint(i, canonicalInventoryProfile);
    } finally {
      spy.mockRestore();
    }
    expect(actual!).toBe(v.sha256);
    const ordinary = await inventoryFingerprint(i);
    const cy = new Intl.Collator("cy");
    const changed = vi
      .spyOn(String.prototype, "localeCompare")
      .mockImplementation(function (this: string, other: string) {
        return cy.compare(String(this), other);
      });
    let legacy: string;
    try {
      legacy = await inventoryFingerprint(i);
    } finally {
      changed.mockRestore();
    }
    expect(legacy!).not.toBe(ordinary);
  });
  it("rejects unknown/null profiles, invalid Unicode/numbers, noncanonical keys and deep or oversized containers", () => {
    const i = JSON.parse(vectors.vectors[0].raw).inventory as Inventory;
    for (const p of ["future", null, 42])
      expect(() =>
        inventoryFingerprintJson(i, p as typeof canonicalInventoryProfile),
      ).toThrow(/profil/);
    for (const value of [NaN, Infinity, "\ud800"])
      expect(() =>
        inventoryFingerprintJson(
          { ...i, recording: { value } } as unknown as Inventory,
          canonicalInventoryProfile,
        ),
      ).toThrow();
    const deep: unknown[] = [];
    let next = deep;
    for (let k = 0; k < 40; k++) {
      const item: unknown[] = [];
      next.push(item);
      next = item;
    }
    for (const value of [deep, new Array(4_000_001)])
      expect(() =>
        inventoryFingerprintJson(
          { ...i, recording: { value } } as unknown as Inventory,
          canonicalInventoryProfile,
        ),
      ).toThrow(/Prüfbudget/);
    const upper = JSON.parse(vectors.vectors.at(-1)!.raw).inventory;
    upper.tracks[0].epochId = upper.tracks[0].epochId.toUpperCase();
    expect(() =>
      inventoryFingerprintJson(upper, canonicalInventoryProfile),
    ).toThrow(/Sortier-IDs/);
  });
});
async function fixture() {
  const root = new MemoryDirectory(),
    store = new LocalStore(root as unknown as FileSystemDirectoryHandle);
  const inventory = inventorySchema.parse({
    recording: {
      formatVersion: 1,
      recordingId: crypto.randomUUID(),
      participantId: crypto.randomUUID(),
      participantName: "Profile",
      createdAt: "2026-11-04T10:00:00.000Z",
      appVersion: "test",
      trackIds: [crypto.randomUUID()],
    },
    tracks: [],
    segments: [],
    complete: false,
    issues: [],
  });
  const catalog: Catalog = {
    formatVersion: 1,
    type: "archive",
    path: takePath(inventory.recording),
    inventory,
    fingerprintProfile: canonicalInventoryProfile,
    fingerprint: await inventoryFingerprint(
      inventory,
      canonicalInventoryProfile,
    ),
    files: [],
    originals: [],
  };
  return { root, store, catalog };
}
describe("profiled catalog persistence", () => {
  it("retains unprofiled legacy catalogs and merges matching archive/transfer declarations across profiles", async () => {
    const old = await fixture();
    delete old.catalog.fingerprintProfile;
    old.catalog.fingerprint = await inventoryFingerprint(old.catalog.inventory);
    await old.store.saveCatalog(old.catalog);
    const [legacy] = await old.store.catalogs(false);
    expect(legacy.fingerprintProfile).toBeUndefined();
    expect(legacy.fingerprint).toBe(old.catalog.fingerprint);
    const f = await fixture();
    await f.store.saveCatalog(f.catalog);
    const destinationId = crypto.randomUUID();
    const transfer: Catalog = { ...f.catalog, type: "transfer", destinationId };
    delete transfer.fingerprintProfile;
    transfer.fingerprint = await inventoryFingerprint(transfer.inventory);
    await f.store.saveCatalog(transfer);
    const combined = await f.store.list(false);
    expect(combined).toHaveLength(1);
    expect(combined[0].archive?.fingerprintProfile).toBe(
      canonicalInventoryProfile,
    );
    expect(combined[0].transferredTo).toBe(destinationId);
    transfer.inventory = structuredClone(transfer.inventory);
    transfer.inventory.recording.participantName = "different inventory";
    transfer.fingerprint = await inventoryFingerprint(transfer.inventory);
    await f.store.saveCatalog(transfer);
    expect(await f.store.list(false)).toHaveLength(2);
  });
  it("round trips schema normalization/property reordering and rejects unrecognized profiles before creating directories", async () => {
    const f = await fixture();
    await expect(
      f.store.saveCatalog({
        ...f.catalog,
        fingerprintProfile: "future",
      } as unknown as Catalog),
    ).rejects.toThrow(/Unbekanntes/);
    expect(await Array.fromAsync(f.root.values())).toEqual([]);
    f.catalog.inventory.recording = Object.fromEntries(
      Object.entries(f.catalog.inventory.recording).reverse(),
    ) as Inventory["recording"];
    await f.store.saveCatalog(f.catalog);
    const read = await f.store.catalogs(false);
    expect(read).toHaveLength(1);
    expect(read[0].fingerprintProfile).toBe(canonicalInventoryProfile);
    expect(read[0].fingerprint).toBe(f.catalog.fingerprint);
  });
  it("rejects readback with a dropped profile despite an unchanged fingerprint", async () => {
    const f = await fixture();
    const metadata = await directory(
      f.root as unknown as FileSystemDirectoryHandle,
      [...f.catalog.path, "metadata"],
      true,
    );
    const file = await metadata.getFileHandle(
      `${f.catalog.inventory.recording.participantId}.archive.json`,
      { create: true },
    );
    const get = file.getFile.bind(file);
    vi.spyOn(file, "getFile").mockImplementation(async () => {
      const actual = await get();
      const raw = await actual.text();
      if (!raw) return actual;
      const data = JSON.parse(raw);
      delete data.fingerprintProfile;
      return new File([JSON.stringify(data)], actual.name, {
        lastModified: actual.lastModified,
      });
    });
    await expect(f.store.saveCatalog(f.catalog)).rejects.toThrow(
      /Ablagebeleg konnte nicht bestätigt/,
    );
  });
});
