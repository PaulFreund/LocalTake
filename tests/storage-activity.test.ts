import { afterEach, describe, expect, it, vi } from "vitest";
import {
  backgroundStorage,
  nativeHandle,
  storageBusy,
  storageStall,
  storageActivityPolicy,
} from "../apps/client/src/storage/activity.js";
import { MemoryDirectory } from "./helpers/memory-files.js";

const idleMs = storageActivityPolicy.idleMs;
afterEach(() => {
  vi.useRealTimers();
  storageActivityPolicy.idleMs = idleMs;
});
const root = () =>
  new MemoryDirectory() as unknown as FileSystemDirectoryHandle;

describe("background storage activity", () => {
  it("retains a native call and its lease when an inner deadline has already returned", async () => {
    vi.useFakeTimers();
    const folder = root();
    let release!: () => void,
      lease = true;
    const native = new Promise<void>((resolve) => {
      release = resolve;
    });
    const error = new Error("Inner deadline");
    const first = backgroundStorage([folder], "Preflight", async (activity) => {
      const unlock = activity.hold(() => {
        lease = false;
      });
      void activity.step("Native close", () => native).catch(() => {});
      await Promise.resolve();
      unlock();
      throw error;
    }).catch((value) => value);
    await vi.advanceTimersByTimeAsync(0);
    expect(await first).toBe(error);
    expect(lease).toBe(true);
    expect(storageStall(folder)).toBe(error);
    release();
    await vi.advanceTimersByTimeAsync(0);
    expect(lease).toBe(false);
    expect(storageBusy(folder)).toBe(false);
  });
  it("reports a stall without finishing native work, rejects queued retries, and recovers only after settlement", async () => {
    vi.useFakeTimers();
    const folder = root();
    let release!: () => void;
    const native = new Promise<void>((resolve) => {
      release = resolve;
    });
    let cleanup = false,
      retries = 0;
    const first = backgroundStorage([folder], "Test", async (activity) => {
      try {
        await activity.step("Native close", () => native);
      } finally {
        cleanup = true;
      }
    }).catch((error) => error);
    const queued = backgroundStorage([folder], "Queued", async () => {
      retries++;
    }).catch((error) => error);
    await vi.advanceTimersByTimeAsync(idleMs + 1);
    const error = await first;
    expect(error.name).toBe("StorageTimeoutError");
    expect(await queued).toBe(error);
    expect(cleanup).toBe(false);
    expect(storageStall(folder)).toBe(error);
    expect(storageBusy(folder)).toBe(true);
    await expect(
      backgroundStorage([folder], "Retry", async () => {
        retries++;
      }),
    ).rejects.toBe(error);
    expect(retries).toBe(0);
    release();
    await vi.advanceTimersByTimeAsync(0);
    expect(cleanup).toBe(true);
    expect(storageBusy(folder)).toBe(false);
    expect(storageStall(folder)).toBeUndefined();
    expect(await backgroundStorage([folder], "Recovered", async () => 42)).toBe(
      42,
    );
  });
  it("allows continuous progress far beyond the inactivity budget", async () => {
    vi.useFakeTimers();
    storageActivityPolicy.idleMs = 1000;
    const folder = root();
    const long = backgroundStorage(
      [folder],
      "Long export",
      async (activity) => {
        for (let i = 0; i < 20; i++)
          await activity.step(
            "Next chunk",
            () => new Promise((resolve) => setTimeout(resolve, 900)),
          );
        return "complete";
      },
    );
    await vi.advanceTimersByTimeAsync(18_001);
    expect(await long).toBe("complete");
    expect(storageStall(folder)).toBeUndefined();
  });
  it("preserves native handle identity, File/Blob brands, slicing and stream writes", async () => {
    const folder = root();
    const result = await backgroundStorage(
      [folder],
      "Roundtrip",
      async (activity) => {
        const scoped = activity.directory(folder);
        expect(await scoped.isSameEntry(folder)).toBe(true);
        expect(nativeHandle(scoped)).toBe(folder);
        const file = await scoped.getFileHandle("sample.bin", { create: true });
        const writable = await file.createWritable();
        await new Blob([new Uint8Array([1, 2, 3, 4])])
          .stream()
          .pipeTo(writable);
        const saved = await file.getFile();
        expect(saved).toBeInstanceOf(File);
        expect(saved.slice(1)).toBeInstanceOf(Blob);
        expect([
          ...new Uint8Array(await saved.slice(1, 3).arrayBuffer()),
        ]).toEqual([2, 3]);
        const copy = await scoped.getFileHandle("copy.bin", { create: true });
        await saved.stream().pipeTo(await copy.createWritable());
        expect([
          ...new Uint8Array(await (await copy.getFile()).arrayBuffer()),
        ]).toEqual([1, 2, 3, 4]);
        const names = [];
        for await (const entry of scoped.values()) names.push(entry.name);
        return names;
      },
    );
    expect(result).toEqual(["sample.bin", "copy.bin"]);
  });
  it("serializes healthy work and lets independent folders continue while another stalls", async () => {
    vi.useFakeTimers();
    const a = root(),
      b = root();
    let release!: () => void;
    const held = backgroundStorage(
      [a],
      "Held",
      () =>
        new Promise<void>((resolve) => {
          release = resolve;
        }),
    ).catch((error) => error);
    let queued = false;
    const later = backgroundStorage([a], "Later", async () => {
      queued = true;
    });
    await vi.advanceTimersByTimeAsync(100);
    expect(queued).toBe(false);
    expect(await backgroundStorage([b], "Independent", async () => "ok")).toBe(
      "ok",
    );
    release();
    await vi.advanceTimersByTimeAsync(0);
    await held;
    await later;
    expect(queued).toBe(true);
  });
});
