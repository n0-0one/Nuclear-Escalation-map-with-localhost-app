// A battle in sections of plain numbers (crates/engine/src/lite.rs), turned back
// into the shape the interface knows. That is how a phone gets the live battle
// and how earlier battles are kept. A section that did not change keeps its old
// objects, so nothing that depends on it is worked out again.
//
// Moments ("back at", "arrives at") are on the battle's clock here, not seconds
// from now.

import type { Alert, Contact, Convoy, Cue, LogEntry, Opportunity, Player, Proof, ShipView, Snapshot, Suspect } from "./types";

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

export class Sections {
  kept: Record<string, any> = {};
  private contacts: Contact[] = [];
  private parts: unknown[] = [];

  /** Takes in the sections that changed. */
  take(set: Record<string, any>) {
    for (const [name, raw] of Object.entries(set)) this.kept[name] = read[name]?.(raw) ?? raw;
    if (set.convoys || set.battle) {
      const mine = this.kept.battle?.team ?? 1;
      for (const convoy of (this.kept.convoys ?? []) as Convoy[]) convoy.enemy = convoy.team !== mine;
    }
  }

  /** One list out of three sections, made again only when one of them changed. */
  private allContacts(): Contact[] {
    const parts = [this.kept.air, this.kept.ground, this.kept.marks];
    if (parts.some((part, i) => part !== this.parts[i])) {
      this.parts = parts;
      this.contacts = parts.flat();
    }
    return this.contacts;
  }

  snapshot(seq: number): Snapshot {
    const { now, map, battle, dead, convoys, alerts, crowds, cues, log, owners, ships, suspects } = this.kept;
    const me = now.me;
    const player: Player | null = me && { p: [me[0], me[1]], dir: direction(me[2], me[3]), alt_m: me[4], tas_kmh: me[5], vehicle: null, vehicle_name: me[6], br: null, grid: me[7] };
    return {
      seq, link: now.link, unknown_map: map.unknown, bounds: map.bounds, battle: { ...battle, clock_s: now.clock, mission_status: "" }, player,
      contacts: this.allContacts(), units: dead, convoys, alerts, opportunities: crowds as Opportunity[], cues,
      schedules: [], log, settings: {} as Snapshot["settings"], demo: map.demo, recording: null, diag: {}, owners, ships, suspects,
    };
  }
}
