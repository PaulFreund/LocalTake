import { describe, expect, it } from "vitest";
import { SessionClock } from "../apps/client/src/core/clock.js";
describe("session clock", () => {
  it("estimates offset and drift while filtering slow asymmetric samples", () => {
    const clock = new SessionClock();
    for (let t = 0; t <= 120_000; t += 10_000) {
      const offset = 700 + t * 0.0001;
      clock.accept(t, t + 10 + offset, t + 12 + offset, t + 22, "epoch-a");
    }
    expect(clock.toSession(120_000) - 120_000).toBeCloseTo(712, 0);
    expect(clock.snapshot().drift).toBeCloseTo(1.0001, 5);
    clock.accept(121_000, 122_000, 122_001, 122_001, "epoch-a");
    expect(clock.toSession(122_000) - 122_000).toBeCloseTo(712.2, 0);
  });
  it("keeps the known timeline across a coordinator restart", () => {
    const clock = new SessionClock();
    clock.accept(1000, 1510, 1511, 1021, "old");
    const before = clock.toSession(5000);
    clock.accept(4990, 100, 101, 5011, "new");
    expect(clock.toSession(5000)).toBeCloseTo(before, 5);
  });
  it("stores the same server reference for a surviving page and a new page after restart", () => {
    const surviving = new SessionClock();
    surviving.accept(1000, 1510, 1511, 1021, "old");
    surviving.accept(4990, 100, 101, 5011, "new");
    const reopened = new SessionClock();
    reopened.accept(2990, 100, 101, 3011, "new");
    const oldPage = JSON.parse(JSON.stringify(surviving.snapshot(5000)));
    const newPage = JSON.parse(JSON.stringify(reopened.snapshot(3000)));
    expect(oldPage.epoch).toBe("new");
    expect(newPage.epoch).toBe("new");
    expect(
      oldPage.localMs +
        oldPage.offsetMs +
        (5000 - oldPage.localMs) * oldPage.drift,
    ).toBeCloseTo(100, 5);
    expect(
      newPage.localMs +
        newPage.offsetMs +
        (3000 - newPage.localMs) * newPage.drift,
    ).toBeCloseTo(100, 5);
    expect(surviving.serverToLocal(100)).toBeCloseTo(5000, 5);
    expect(reopened.serverToLocal(100)).toBeCloseTo(3000, 5);
  });
  it("keeps the measured reference when later snapshots have no new probes", () => {
    const clock = new SessionClock();
    for (const t of [0, 1000, 2000])
      clock.accept(t, t + 502, t + 502, t + 4, "epoch-a");

    const first = clock.snapshot(3000);
    const later = clock.snapshot(50_000);
    expect(first.localMs).toBe(2002);
    expect(later.localMs).toBe(first.localMs);
    expect(later.offsetMs).toBe(first.offsetMs);
    expect(later.samples).toBe(3);
    expect(later.uncertaintyMs).toBe(first.uncertaintyMs);
    expect(clock.toSession(50_000)).toBe(50_500);
  });
  it("does not refresh the stored reference with an excluded slow reply", () => {
    const clock = new SessionClock();
    for (const t of [0, 1000, 2000])
      clock.accept(t, t + 502, t + 502, t + 4, "epoch-a");
    clock.accept(20_000, 20_700, 20_700, 21_000, "epoch-a");

    const snapshot = clock.snapshot(21_100);
    expect(snapshot.localMs).toBe(2002);
    expect(snapshot.samples).toBe(3);
    expect(snapshot.uncertaintyMs).toBe(2);
    expect(snapshot.offsetMs).toBe(500);
    expect(clock.toSession(21_100)).toBe(21_600);
  });
  it("advances on a selected probe and retains the latest reference after an older reply", () => {
    const clock = new SessionClock();
    for (const t of [0, 1000, 2000, 30_000, 1500])
      clock.accept(t, t + 502, t + 502, t + 4, "epoch-a");

    const snapshot = clock.snapshot(90_000);
    expect(snapshot.localMs).toBe(30_002);
    expect(snapshot.samples).toBe(5);
    expect(snapshot.epoch).toBe("epoch-a");
    expect(clock.toSession(90_000)).toBe(90_500);
  });
});
