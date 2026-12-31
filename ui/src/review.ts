// Looking at an earlier battle again. The app keeps the last ones by itself
// (crates/engine/src/diary.rs); here one is put back on the map, moment by
// moment. The live battle goes on being followed meanwhile.

import { signal } from "@preact/signals";
import { Sections } from "./lite";
import { guest } from "./remote";
import { liveSnapshot, snapshot, variant, watchingAgain } from "./store";
import { command } from "./transport";
import type { Cue, Snapshot } from "./types";

export interface Battle { id: string; unix: number; level: string; era: string; team: number; seconds: number; bytes: number }
interface Moment { t: number; set: Record<string, any> }
export interface Review {
  battle: Battle; length: number;
  /** When units were destroyed: moment and how many more. */
  losses: [number, number][];
}

export const battles = signal<Battle[] | null>(null);
export const review = signal<Review | null>(null);
export const reviewAt = signal(0);
export const playing = signal(false);
export const speed = signal(5);
export const reviewProblem = signal("");

let moments: Moment[] = [], sections = new Sections(), next = 0;

export async function listBattles() {
  // another computer in the network sees the battle that is going on, not the diary
  battles.value = guest.peek() ? [] : await command<Battle[]>("battles").catch(() => []);
}

/** The numbers are on the battle's clock; the app's own window counts from now. */
function fromNow(s: Snapshot): Snapshot {
  const clock = s.battle.clock_s ?? 0, me = s.player, v = variant.peek();
  const angle = (dx: number, dy: number) => ((Math.atan2(dx, dy) * 180) / Math.PI + 360) % 360;
  const cues = (s.cues as Partial<Cue>[]).flatMap((cue) => {
    const p = v?.sites[cue.site!]?.p;
    if (!p || !me) return [];
    const dx = p[0] - me.p[0], dy = p[1] - me.p[1], dist_m = Math.hypot(dx, dy), bearing = angle(dx, dy);
    const relative = ((bearing - angle(me.dir[0], me.dir[1]) + 540) % 360) - 180;
    return [{ ...cue, p, dist_m, bearing, relative, inside: dist_m < cue.reach_m!, grid: null } as Cue];
  });
  return {
    ...s, link: "battle", settings: liveSnapshot.peek()?.settings ?? s.settings, demo: null, cues: cues.sort((a, b) => a.dist_m - b.dist_m),
    units: s.units.map(([site, slot, status, proof, seen, back]) => [site, slot, status, proof, seen, back === null ? null : back - clock]),
    convoys: s.convoys.map((c) => ({ ...c, eta_s: c.eta_s === null ? null : Math.max(0, c.eta_s - clock), unseen_s: c.unseen_s === null ? null : Math.max(0, clock - c.unseen_s) })),
    alerts: s.alerts.map((a) => ({ ...a, eta_s: Math.max(0, a.eta_s - clock) })),
    suspects: s.suspects?.map((x) => ({ ...x, ago_s: Math.max(0, clock - x.ago_s) })),
  };
}

export function seek(t: number) {
  const to = Math.max(0, Math.min(review.peek()?.length ?? 0, t));
  if (!moments.length) return;
  if (to < (moments[next - 1]?.t ?? 0)) [sections, next] = [new Sections(), 0];
  while (next < moments.length && (next === 0 || moments[next].t <= to)) sections.take(moments[next++].set);
  reviewAt.value = to;
  snapshot.value = fromNow(sections.snapshot(-next));
}

export async function openBattle(battle: Battle) {
  reviewProblem.value = "";
  try {
    const text = await command<string>("battle_load", { id: battle.id });
    moments = text.split("\n").slice(1).flatMap((line) => {
      try {
        return line ? [JSON.parse(line) as Moment] : [];
      } catch {
        return []; // cut off in the middle
      }
    });
    if (!moments.length) throw new Error("Nothing was kept of it");
  } catch (error) {
    reviewProblem.value = `This battle cannot be opened: ${(error as Error).message ?? error}`;
    return;
  }
  let dead = 0;
  const losses: [number, number][] = [];
  for (const { t, set } of moments) {
    const count = set.dead?.length ?? dead;
    if (count > dead) losses.push([t, count - dead]);
    dead = count;
  }
  [sections, next] = [new Sections(), 0];
  watchingAgain.value = true;
  review.value = { battle, length: moments[moments.length - 1].t, losses };
  seek(0);
  playing.value = true;
}

export function closeReview() {
  playing.value = false;
  review.value = null;
  moments = [];
  watchingAgain.value = false;
  snapshot.value = liveSnapshot.peek();
}

export async function deleteBattle(battle: Battle) {
  await command("battle_delete", { id: battle.id }).catch(() => {});
  listBattles();
}

// plays on
let last = 0;
playing.subscribe((on) => {
  if (!on) return;
  last = performance.now();
  const step = () => {
    if (!playing.peek() || !review.peek()) return;
    const now = performance.now();
    seek(reviewAt.peek() + ((now - last) / 1000) * speed.peek());
    last = now;
    if (reviewAt.peek() >= review.peek()!.length) playing.value = false;
    else setTimeout(step, 200);
  };
  step();
});
