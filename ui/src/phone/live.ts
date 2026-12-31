// The battle as a phone gets it: sections of plain numbers, only those that
// changed (crates/engine/src/lite.rs). They are kept here and turned back into
// the shape the rest of the interface knows. A section that did not change keeps
// its old objects, so nothing that depends on it is worked out again.
//
// Moments ("back at", "arrives at") are on the battle's clock here, not seconds
// from now: use `left()` for a countdown.

import { signal } from "@preact/signals";
import { follow } from "../remote";
import type { Alert, Contact, Convoy, Cue, LogEntry, Opportunity, Player, Proof, ShipView, Snapshot, Suspect } from "../types";

/** Sites with something on the game's map right now. */
export const seenSites = signal<Set<number>>(new Set());
/** The battle's clock in seconds, and when it was read. */
let clock: number | null = null, clockAt = 0;
export const now = () => (clock === null ? null : clock + (performance.now() - clockAt) / 1000);
/** Seconds until a moment on the battle's clock. */
export const left = (moment: number) => Math.max(0, moment - (now() ?? 0));

const SIDE = ["unknown", "ally", "enemy"] as const;
const PROOF: Proof[] = ["none", "likely", "confirmed", "manual"];
const direction = (x: number, y: number): [number, number] => [x / 100, y / 100];

/** What each section turns into. */
const read: Record<string, (raw: any) => any> = {
  air: (list: number[][]): Contact[] => list.map(([x, y, dx, dy, side]) => ({ p: [x, y], dir: direction(dx, dy), aff: SIDE[side], kind: "air", icon: "", blink: false })),
  ground: (list: number[][]): Contact[] => list.map(([x, y, side]) => ({ p: [x, y], dir: [0, 0], aff: SIDE[side], kind: "ground", icon: "", blink: false })),
  marks: (list: any[][]): Contact[] => list.map(([kind, x, y, side]) => ({ p: [x, y], dir: [0, 0], aff: SIDE[side], kind, icon: "", blink: false })),
  dead: (list: any[][]): Snapshot["units"] => list.map(([site, slot, proof, back]) => [site, slot, "destroyed", PROOF[proof], false, back]),
  ships: (list: any[][]): ShipView[] => list.map(([site, x, y, dx, dy, state, destroyed]) => ({ site, p: [x, y], dir: direction(dx, dy), state, destroyed, unseen_s: null })),
  convoys: (list: any[][]): Convoy[] => list.map(([id, team, n, x, y, dx, dy, state, kind, from, to, arrives, seen]) => ({
    id, team, enemy: false, n, p: [x, y], dir: direction(dx, dy), speed: 0, from, to, band: [], ahead: [],
    state: (["observed", "predicted", "scheduled"] as const)[state], kind: ([null, "supply", "armor"] as const)[kind], eta_s: arrives, unseen_s: seen,
  })),
  cues: (list: number[][]): Partial<Cue>[] => list.map(([site, reach_m, alive, total]) => ({ site, reach_m, alive, total })),
  alerts: (list: any[]): Alert[] => list.map(({ at, ...alert }) => ({ ...alert, eta_s: at })),
  suspects: (list: any[][]): Suspect[] => list.map(([name, at, count, units]) => ({ name, ago_s: at, count, units })),
  log: (list: any[][]): LogEntry[] => list.map(([battle_t, kind, text, site]) => ({ at: 0, battle_t, kind, text, site })),
};
const kept: Record<string, any> = {};

let contacts: Contact[] = [], contactParts: unknown[] = [];
/** One list out of three sections, made again only when one of them changed. */
function allContacts(): Contact[] {
  const parts = [kept.air, kept.ground, kept.marks];
  if (parts.some((part, i) => part !== contactParts[i])) {
    contactParts = parts;
    contacts = parts.flat();
  }
  return contacts;
}

function assemble(seq: number): Snapshot {
  const { now, map, battle } = kept;
  const me = now.me;
  const player: Player | null = me && { p: [me[0], me[1]], dir: direction(me[2], me[3]), alt_m: me[4], tas_kmh: me[5], vehicle: null, vehicle_name: me[6], br: null, grid: me[7] };
  return {
    seq, link: now.link, unknown_map: map.unknown, bounds: map.bounds, battle: { ...battle, clock_s: now.clock, mission_status: "" }, player,
    contacts: allContacts(), units: kept.dead, convoys: kept.convoys, alerts: kept.alerts, opportunities: kept.crowds as Opportunity[], cues: kept.cues,
    schedules: [], log: kept.log, settings: {} as Snapshot["settings"], demo: map.demo, recording: null, diag: {}, owners: kept.owners, ships: kept.ships, suspects: kept.suspects,
  };
}

export const followLite = (onSnapshot: (s: Snapshot) => void) =>
  follow("lite", ({ version, set }) => {
    for (const [name, raw] of Object.entries(set)) kept[name] = read[name]?.(raw) ?? raw;
    if (set.convoys || set.battle) {
      const mine = kept.battle?.team ?? 1;
      for (const convoy of kept.convoys as Convoy[]) convoy.enemy = convoy.team !== mine;
    }
    if (set.seen) seenSites.value = new Set(kept.seen);
    if (set.now) [clock, clockAt] = [kept.now.clock, performance.now()];
    onSnapshot(assemble(version));
  });
