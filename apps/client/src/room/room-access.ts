import { storageDeadline } from "../storage/deadline.js";
import {
  isSavedRoom,
  rememberRoom,
  savedRooms,
  type SavedRoom,
} from "./session-link.js";

// Identity must commit before a socket can use it. localStorage is only a cache:
// a completed setItem did not survive an observed abrupt browser termination.
const database = "localtake-room-access";
const storeName = "rooms";
const writes = new Map<string, Promise<void>>();

function roomRequest<T>(
  mode: IDBTransactionMode,
  operation: (store: IDBObjectStore) => IDBRequest<T>,
): Promise<T> {
  return storageDeadline(
    (signal) =>
      new Promise<T>((resolve, reject) => {
        let db: IDBDatabase | undefined;
        let transaction: IDBTransaction | undefined;
        let settled = false;
        const finish = (error: unknown, value?: T) => {
          if (settled) return;
          settled = true;
          signal.removeEventListener("abort", aborted);
          db?.close();
          if (error) reject(error);
          else resolve(value as T);
        };
        const aborted = () => {
          try {
            transaction?.abort();
          } catch {
            /* already completed */
          }
          finish(
            signal.reason || new DOMException("Abgebrochen", "AbortError"),
          );
        };
        signal.addEventListener("abort", aborted, { once: true });
        try {
          signal.throwIfAborted();
          const open = indexedDB.open(database, 1);
          open.onupgradeneeded = () => {
            if (settled) {
              open.transaction?.abort();
              return;
            }
            open.result.createObjectStore(storeName);
          };
          open.onblocked = () =>
            finish(
              new Error(
                "Raumzugangsspeicher wird von einem anderen Tab blockiert. Andere LocalTake-Tabs schließen und erneut versuchen.",
              ),
            );
          open.onerror = () =>
            finish(
              open.error ||
                new Error("Raumzugangsspeicher konnte nicht geöffnet werden."),
            );
          open.onsuccess = () => {
            db = open.result;
            if (settled) {
              db.close();
              return;
            }
            db.onversionchange = () => db?.close();
            try {
              transaction = db.transaction(
                storeName,
                mode,
                mode === "readwrite" ? { durability: "strict" } : undefined,
              );
              transaction.onabort = () =>
                finish(
                  transaction?.error ||
                    new Error("Raumzugang wurde nicht gespeichert."),
                );
              // Completion, rather than a successful put request, is the boundary.
              let value: T;
              transaction.oncomplete = () => finish(undefined, value);
              if (mode === "readwrite" && transaction.durability !== "strict")
                throw new Error(
                  "Der Browser unterstützt keine strikte Speicherung des Raumzugangs.",
                );
              const request = operation(transaction.objectStore(storeName));
              request.onsuccess = () => {
                value = request.result;
              };
            } catch (error) {
              try {
                transaction?.abort();
              } catch {
                /* already completed */
              }
              finish(error);
            }
          };
        } catch (error) {
          finish(error);
        }
      }),
    "Raumzugangsspeicher",
    5_000,
  );
}

function cache(room: SavedRoom) {
  try {
    rememberRoom(room);
  } catch {
    /* durable journal remains authoritative */
  }
}

export async function persistRoomAccess(room: SavedRoom): Promise<void> {
  if (!isSavedRoom(room)) throw new Error("Ungültiger Raumzugang.");
  const copy = structuredClone(room);
  const id = copy.credentials.roomId;
  // Keep calls for one room in order, including delayed opens/commit callbacks.
  // A superseded join may finish saving, but cannot overwrite a newer write.
  const write = (writes.get(id) || Promise.resolve())
    .catch(() => undefined)
    .then(async () => {
      await roomRequest("readwrite", (store) => store.put(copy, id));
      cache(copy);
    });
  writes.set(id, write);
  try {
    await write;
  } finally {
    if (writes.get(id) === write) writes.delete(id);
  }
}

export async function readRoomAccess(
  roomId: string,
): Promise<SavedRoom | undefined> {
  const value: unknown = await roomRequest("readonly", (store) =>
    store.get(roomId),
  );
  if (value === undefined) return savedRooms()[roomId]; // migrated by the next join
  if (!isSavedRoom(value) || value.credentials.roomId !== roomId)
    throw new Error(
      "Gespeicherter Raumzugang ist beschädigt. Der bestehende Zugang wird nicht ersetzt.",
    );
  cache(value);
  return value;
}
