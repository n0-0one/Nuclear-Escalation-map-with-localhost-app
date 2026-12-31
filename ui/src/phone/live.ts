// The live battle on a phone: asks the app on the PC for what changed and keeps
// the rest (../lite.ts). Use `left()` for a countdown.

import { signal } from "@preact/signals";
import { Sections } from "../lite";
import { follow } from "../remote";
import { subscribe } from "../transport";
import type { Snapshot } from "../types";

/** Sites with something on the game's map right now. */
export const seenSites = signal<Set<number>>(new Set());
/** The battle's clock in seconds, and when it was read. */
let clock: number | null = null, clockAt = 0;
export const now = () => (clock === null ? null : clock + (performance.now() - clockAt) / 1000);
/** Seconds until a moment on the battle's clock. */
export const left = (moment: number) => Math.max(0, moment - (now() ?? 0));

const sections = new Sections();
export const followLite = (onSnapshot: (s: Snapshot) => void) =>
  follow("lite", ({ version, set }) => {
    sections.take(set);
    if (set.seen) seenSites.value = new Set(sections.kept.seen);
    if (set.now) [clock, clockAt] = [sections.kept.now.clock, performance.now()];
    onSnapshot(sections.snapshot(version));
  });

/** The same out of whole pictures, which count from now and not on the battle's clock (browser version). */
export const followWhole = (onSnapshot: (s: Snapshot) => void) =>
  subscribe((s) => {
    [clock, clockAt] = [s.battle.clock_s, performance.now()];
    const then = clock ?? 0, seen = new Set(s.units.filter((unit) => unit[4]).map(([site]) => site));
    if (seen.size !== seenSites.peek().size || [...seen].some((site) => !seenSites.peek().has(site))) seenSites.value = seen;
    onSnapshot({
      ...s,
      units: s.units.map(([site, slot, status, proof, visible, back]) => [site, slot, status, proof, visible, back === null ? null : back + then]),
      convoys: s.convoys.map((c) => ({ ...c, eta_s: c.eta_s === null ? null : c.eta_s + then })),
      alerts: s.alerts.map((a) => ({ ...a, eta_s: a.eta_s + then })),
    });
  });
