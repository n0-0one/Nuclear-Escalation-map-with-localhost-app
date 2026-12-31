// App state. Signals keep rendering cheap: only what changed re-renders.

import { computed, effect, signal, untracked } from "@preact/signals";
import { command, isDesktop, packJson, shell, subscribe } from "./transport";
import type { Core, Level, Manifest, Settings, ShipView, Site, Snapshot, Status, Proof, UnitSpec, Variant } from "./types";

export const core = signal<Core | null>(null);
export const manifest = signal<Manifest | null>(null);
/** What the map shows: the battle now, or an earlier one that is being looked at again. */
export const snapshot = signal<Snapshot | null>(null);
/** The battle now, whatever is on the map. */
export const liveSnapshot = signal<Snapshot | null>(null);
export const watchingAgain = signal(false);
export const level = signal<Level | null>(null);
export const loadError = signal<string | null>(null);
/** One-line message from the app itself (for example "new map data ready"). */
export const notice = signal<string | null>(null);
/** The message above is about something a restart applies: offer it as a button. */
export const noticeRestart = signal(false);
export const UNKNOWN_MAP = "_live";

/** Groups of site categories the map can be filtered by. */
export const FILTERS: { id: string; label: string; cats: string[] }[] = [
  { id: "sam", label: "SAM sites", cats: ["long_sam", "short_sam"] },
  { id: "spaa", label: "SPAA", cats: ["sam_cover", "spaa_cover"] },
  { id: "airfields", label: "Airfields", cats: ["airfield"] },
  { id: "depots", label: "Depots", cats: ["assembly_area", "fuel_factory", "ammo_factory"] },
  { id: "strongpoints", label: "Strongpoints", cats: ["strongpoint"] },
  { id: "radars", label: "Radars", cats: ["ew_radar"] },
  { id: "ships", label: "Ships", cats: ["ship"] },
  { id: "launchers", label: "Launchers", cats: ["mlrs", "tbm", "coastal"] },
  { id: "convoys", label: "Convoys", cats: [] },
];

interface Prefs {
  level: string; variant: string; era: string; team: number;
  tab: "strike" | "defence" | "convoys" | "log";
  /** Overlays drawn on top of the sites. */
  layers: Record<string, boolean>;
  /** Filter ids to show; empty means everything. */
  show: string[];
  /** Hide friendly forces. */
  enemyOnly: boolean;
  sound: boolean; rail: boolean;
  /** Map symbols: the app's simple ones, or the game's War Thunder, NATO or USSR sets. */
  iconStyle: "simple" | "wt" | "nato" | "ussr";
  /** Keep the map centred on the player during a battle. */
  follow: boolean;
  /** Terrain cover: follow the player's altitude, or use the fixed one. */
  coverLive: boolean; coverAlt: number; coverAgl: boolean;
  /** How light the map picture is: 0 darker, 0.5 the game's own picture, 1 lighter. */
  mapLight: number;
  /** Size of the whole interface (desktop app) and of the symbols on the map; 1 is normal. */
  uiScale: number; symbolScale: number;
  /** How soon every vehicle is drawn on its own while zooming in. */
  vehicles: "early" | "normal" | "late";
  /** Version of these preferences, to move older saved ones to new defaults. */
  v: number;
}
const defaults: Prefs = {
  level: "", variant: "standard", era: "", team: 1, tab: "strike",
  // Names and convoy roads show on hover; the two layers keep them on all the time.
  layers: { cover: false, rings: true, radar: false, routes: false, grid: true, labels: false, aircraft: true, tracks: true },
  show: [], enemyOnly: false,
  sound: true, rail: true, iconStyle: "nato", follow: false, coverLive: true, coverAlt: 500, coverAgl: false, mapLight: 0.5,
  uiScale: 1, symbolScale: 1, vehicles: "normal", v: 2,
};
function readPrefs(): Prefs {
  try {
    const saved = JSON.parse(localStorage.getItem("ntl.prefs") || "{}");
    const layers = { ...defaults.layers, ...(saved.layers || {}) };
    if ((saved.v ?? 1) < 2) {
      // 2.7: a quieter map. Names and convoy roads moved to hover.
      layers.labels = false;
      layers.routes = false;
    }
    return { ...defaults, ...saved, layers, v: defaults.v };
  } catch {
    return defaults;
  }
}
export const prefs = signal<Prefs>(readPrefs());
/** The mini map window shares this storage but never changes a preference: its copy may be old. */
const isMiniMap = new URLSearchParams(location.search).has("overlay");
const savePrefs = () => {
  if (isMiniMap) return;
  try {
    localStorage.setItem("ntl.prefs", JSON.stringify(prefs.peek()));
  } catch {
    /* storage unavailable: preferences just do not persist */
  }
};
let saveTimer = 0;
prefs.subscribe(() => {
  // not on every step of a slider
  clearTimeout(saveTimer);
  saveTimer = window.setTimeout(savePrefs, 250);
});
window.addEventListener("pagehide", savePrefs);
if (isDesktop && !isMiniMap) {
  // The desktop window zooms as a whole, map included, so everything stays sharp.
  const scale = computed(() => prefs.value.uiScale);
  effect(() => void shell("set_scale", { scale: scale.value }).catch(() => {}));
}
export const setPref = (patch: Partial<Prefs>) => (prefs.value = { ...prefs.value, ...patch });
export const toggleLayer = (key: string) => setPref({ layers: { ...prefs.value.layers, [key]: !prefs.value.layers[key] } });

/** Categories currently shown, or null when nothing is filtered out. */
export const shownCategories = computed<Set<string> | null>(() => {
  const show = prefs.value.show;
  if (!show.length) return null;
  return new Set(FILTERS.filter((f) => show.includes(f.id)).flatMap((f) => f.cats));
});
export const convoysShown = computed(() => !prefs.value.show.length || prefs.value.show.includes("convoys"));
export function siteShown(site: Site, si?: number): boolean {
  const cats = shownCategories.value;
  const owner = si !== undefined ? siteStates.value.get(si)?.owner ?? site.team : site.team;
  if (prefs.value.enemyOnly && owner !== enemyTeam.value) return false;
  return !cats || cats.has(site.cat);
}
/** Click = show only this; with Ctrl/Shift/Cmd = add or remove it. */
export function pickFilter(id: string | null, additive: boolean) {
  const current = prefs.value.show;
  if (id === null) return setPref({ show: [] });
  if (additive) return setPref({ show: current.includes(id) ? current.filter((x) => x !== id) : [...current, id] });
  setPref({ show: current.length === 1 && current[0] === id ? [] : [id] });
}

/** Selected site index in the current variant. */
export const selected = signal<number | null>(null);
export const hovered = signal<number | null>(null);
/** A single vehicle under the pointer (at close zoom): site index and slot. */
export const hoveredUnit = signal<{ site: number; slot: number } | null>(null);
/** An enemy or friendly column under the pointer (convoy id). */
export const hoveredConvoy = signal<number | null>(null);
/** A depot building under the pointer (at close zoom): site index and building index. */
export const hoveredBuilding = signal<{ site: number; index: number } | null>(null);
/** Sites drawn as one symbol when zoomed out, while the pointer rests on them. */
export const hoveredCluster = signal<number[] | null>(null);
/** Where the pointer is while hovering a site, in window pixels. */
export const hoverAt = signal<{ x: number; y: number } | null>(null);
/** Ask the map to centre on a world position. */
export const focusRequest = signal<{ p: [number, number]; zoom?: number; n: number } | null>(null);
let focusCount = 0;
export const focusOn = (p: [number, number], zoom?: number) => (focusRequest.value = { p, zoom, n: ++focusCount });

const live = computed(() => {
  const s = snapshot.value;
  return !!s && s.link === "battle" && (!!s.battle.level || s.unknown_map);
});
export const isLive = live;

/** Many enemy vehicles in one place: a column at a site, or columns meeting. */
export interface Crowd { p: [number, number]; r: number; count: number; site: number | null }
export const crowds = computed<Crowd[]>(() => {
  const s = live.value ? snapshot.value : null;
  if (!s) return [];
  const size = new Map(s.convoys.map((c) => [c.id, c.n]));
  const found: Crowd[] = [];
  for (const o of s.opportunities) {
    // Fixed units alone are there all battle long: not news.
    if (!o.convoys.length) continue;
    const moving = o.convoys.reduce((n, id) => n + (size.get(id) ?? 0), 0);
    // One column on its own is not a crowd; it has to meet a site or another column.
    if (o.convoys.length + (o.count > moving ? 1 : 0) < 2) continue;
    found.push({ p: o.p, r: o.r, count: o.count, site: o.site });
  }
  // overlapping spots are one crowd: keep the biggest
  const kept: Crowd[] = [];
  for (const crowd of found.sort((a, b) => b.count - a.count)) {
    if (kept.every((k) => Math.hypot(k.p[0] - crowd.p[0], k.p[1] - crowd.p[1]) > (k.r + crowd.r) * 1.1)) kept.push(crowd);
  }
  return kept;
});

/** What the map shows: the live battle when there is one, otherwise the user's pick. */
export const view = computed(() => {
  const s = snapshot.value;
  const p = prefs.value;
  const c = core.value;
  const fallbackLevel = p.level || c?.levels[0]?.id || "";
  const fallbackEra = p.era || c?.eras[c.eras.length - 1]?.id || "";
  if (s && s.link === "battle" && s.unknown_map) {
    // A map the data pack does not know: show the game's own picture of it.
    return { level: UNKNOWN_MAP, variant: "standard", era: fallbackEra, team: 1, live: true };
  }
  if (s && live.value) {
    return {
      level: s.battle.level!, variant: s.battle.variant ?? p.variant, era: s.battle.era ?? fallbackEra,
      team: s.battle.team ?? p.team, live: true,
    };
  }
  return { level: fallbackLevel, variant: p.variant, era: fallbackEra, team: p.team, live: false };
});

/** The two parts of `view` that decide what is loaded; unlike `view` they do not change with every snapshot. */
export const viewLevel = computed(() => view.value.level);
export const viewVariant = computed(() => view.value.variant);
/**
 * The map and layout to show, or null while it is being loaded. A battle names
 * sites by their number, so its numbers must never be looked up on the map
 * that was shown before.
 */
export const variant = computed<Variant | null>(() => {
  const l = level.value;
  if (!l || l.id !== viewLevel.value) return null;
  return l.variants.find((v) => v.id === viewVariant.value) ?? l.variants[0] ?? null;
});
/** What the pointer rests on and what was clicked belong to one map and layout. */
effect(() => {
  variant.value;
  untracked(() => {
    selected.value = hovered.value = hoveredUnit.value = hoveredConvoy.value = hoveredBuilding.value = hoveredCluster.value = hoverAt.value = null;
  });
});
export const eraIndex = computed(() => Math.max(0, core.value?.eras.findIndex((e) => e.id === view.value.era) ?? 0));

export interface SiteState {
  alive: number; total: number; visible: number;
  /** Every unit destroyed. */
  destroyed: boolean;
  /** Air defence with all its weapons destroyed (radars may be left). */
  disarmed: boolean;
  units: Map<number, [Status, Proof, boolean, number | null]>;
  /** The depot's buildings by index: what is known about each. */
  buildings: Map<number, [Status, Proof, boolean, number | null]>;
  /** A depot whose main building is destroyed; seconds until it is repaired, if known. */
  repairIn: number | null;
  /** Who holds the site now, and whether that changed during the battle. */
  owner: number; captured: boolean; captureProof: Proof | null;
  /** Where it is now: a ship's live or estimated position, else the site's own. */
  p: [number, number];
  ship: ShipView | null;
}

/** Buildings share the unit list; their slots start here (see the engine's world.rs). */
export const BUILDING_SLOT = 1000;
const ARMED_CATS = new Set(["long_sam", "short_sam", "sam_cover", "spaa_cover", "ship"]);

/** Parts of the battle as signals of their own: on a phone most of them stay the same from one picture to the next. */
const liveUnits = computed(() => (live.value ? snapshot.value!.units : null));
const liveOwners = computed(() => (live.value ? snapshot.value!.owners : null));
const liveShips = computed(() => (live.value ? snapshot.value!.ships : null));

/** Per-site roll-up of unit states for the current battle. */
export const siteStates = computed<Map<number, SiteState>>(() => {
  const out = new Map<number, SiteState>();
  const v = variant.value;
  if (!v) return out;
  const bit = eraIndex.value;
  v.sites.forEach((site, si) => {
    const total = site.units.filter((u) => (u.e >> bit) & 1).length;
    out.set(si, { alive: total, total, destroyed: false, disarmed: false, visible: 0, units: new Map(), buildings: new Map(), repairIn: null, owner: site.team, captured: false, captureProof: null, p: site.p, ship: null });
  });
  const units = core.value?.units ?? {};
  if (liveUnits.value) {
    for (const [si, slot, status, proof, visible, eta] of liveUnits.value) {
      const state = out.get(si);
      if (!state) continue;
      if (slot >= BUILDING_SLOT) {
        state.buildings.set(slot - BUILDING_SLOT, [status, proof, visible, eta]);
        continue;
      }
      state.units.set(slot, [status, proof, visible, eta]);
      if (status === "destroyed") state.alive -= 1;
      if (visible) state.visible += 1;
    }
    for (const [si, owner, proof] of liveOwners.value ?? []) {
      const state = out.get(si);
      if (!state) continue;
      state.owner = owner;
      state.captured = owner !== v.sites[si].team;
      state.captureProof = proof;
    }
    for (const ship of liveShips.value ?? []) {
      const state = out.get(ship.site);
      if (!state) continue;
      state.ship = ship;
      state.p = ship.p;
    }
    out.forEach((state, si) => {
      const site = v.sites[si];
      // A depot is its main building: it can stand without guards, or be gone while they live.
      const main = state.buildings.get((site.bld ?? []).findIndex((b) => (b.e >> bit) & 1));
      state.destroyed = main ? main[0] === "destroyed" : state.total > 0 && state.alive <= 0;
      state.repairIn = main?.[0] === "destroyed" ? main[3] : null;
      if (!ARMED_CATS.has(site.cat) || state.destroyed) return;
      // anything that can shoot at an aircraft
      let armed = 0, armedAlive = 0;
      site.units.forEach((u, slot) => {
        if (!((u.e >> bit) & 1)) return;
        const spec = units[u.u];
        if (!(spec?.eng || spec?.ai_eng || spec?.gun || u.tr)) return;
        armed += 1;
        if (state.units.get(slot)?.[0] !== "destroyed") armedAlive += 1;
      });
      state.disarmed = armed > 0 && armedAlive === 0;
    });
  }
  return out;
});

export const enemyTeam = computed(() => 3 - view.value.team);

export function siteName(site: Site | undefined): string {
  if (!site) return "Site";
  const kind: Record<string, string> = {
    airfield: "Airfield", strongpoint: "Strongpoint", assembly_area: "Vehicle depot", fuel_factory: "Fuel depot",
    ammo_factory: "Ammo depot", long_sam: "Long-range SAM", short_sam: "SAM site", sam_cover: "SAM escort",
    spaa_cover: "SPAA post", ew_radar: "Early-warning radar", radar_pad: "Radar pad", ship: "Ship", mlrs: "MLRS",
    tbm: "Missile launcher", coastal: "Coastal battery", other: "Site",
  };
  if (site.id.includes("airfield_main")) return "Main airfield";
  const battery = /coastal_battery_(\d+)_(?:asm_(\d+)|aa)/.exec(site.id);
  if (battery) return `Coastal battery ${Number(battery[1])} · ${battery[2] ? `launcher ${Number(battery[2])}` : "air defence"}`;
  const number = /_(\d+)$/.exec(site.id)?.[1];
  const base = kind[site.cat] ?? "Site";
  return number ? `${base} ${number}` : base;
}

/** Settings changed here that the engine has not confirmed yet. */
const pending = signal<Partial<Settings>>({});
/** The settings to show: changes appear at once, even while the engine is busy. */
export const settings = computed<Settings | null>(() => {
  const known = liveSnapshot.value?.settings;
  return known ? { ...known, ...pending.value } : null;
});
let sendTimer = 0;
/** What was sent, and the last snapshot seen when the engine took it. */
let sent: { patch: Partial<Settings>; seq: number } | null = null;
/** Changes a setting. The engine is told once per burst, so a slider does not flood it. */
export function applySettings(patch: Partial<Settings>) {
  pending.value = { ...pending.peek(), ...patch };
  clearTimeout(sendTimer);
  sendTimer = window.setTimeout(() => {
    const next = settings.peek(), patch = pending.peek();
    if (!next) return;
    command("set_settings", next)
      .then(() => (sent = { patch, seq: liveSnapshot.peek()?.seq ?? 0 }))
      .catch(() => (pending.value = {}));
  }, 120);
}
liveSnapshot.subscribe((s) => {
  // One snapshot may still be on its way from before the change; the one after it has it.
  if (!sent || !s || s.seq < sent.seq + 2) return;
  const { patch } = sent;
  sent = null;
  pending.value = Object.fromEntries(Object.entries(pending.peek()).filter(([key, value]) => patch[key as keyof Settings] !== value));
});

let started = false;
/** Loads the data and follows the battle. `news`: where the pictures of it come from. */
export function start(news: (onSnapshot: (s: Snapshot) => void) => unknown = subscribe) {
  if (started) return;
  started = true;
  const loadCore = () => packJson<Core>("core.json").then(
    (c) => {
      core.value = c;
      loadError.value = null;
    },
    (e) => {
      loadError.value = `The map data could not be loaded (${e.message}). Trying again…`;
      setTimeout(loadCore, 3000);
    });
  loadCore();
  packJson<Manifest>("manifest.json").then((m) => (manifest.value = m)).catch(() => {});
  news((s) => {
    liveSnapshot.value = s;
    if (!watchingAgain.peek()) snapshot.value = s;
  });
  (window as any).__TAURI__?.event?.listen("data-updated", (event: { payload: string }) => {
    notice.value = `New map data for game version ${event.payload} is ready.`;
    noticeRestart.value = true;
  });

  // Load the level file whenever the shown map changes.
  let loading = "";
  effect(() => {
    const id = view.value.level;
    const c = core.value;
    if (!c || !id || loading === id) return;
    if (id === UNKNOWN_MAP) {
      const bounds = snapshot.peek()?.bounds;
      if (!bounds) return;
      loading = id;
      selected.value = null;
      const empty = { id: "standard", mission: "", mirror: false, sites: [], supply_links: [], armor_links: [], mobile: [], bombers: [], escalation: [] };
      const blank: Level = { id, level: id, name: "Unknown map", bounds, water: 0, variants: [empty] };
      level.value = blank;
      command<number[]>("map_image")
        .then((bytes) => {
          if (loading === id) level.value = { ...blank, image_url: URL.createObjectURL(new Blob([new Uint8Array(bytes)])) };
        })
        .catch(() => {});
      return;
    }
    const ref = c.levels.find((l) => l.id === id);
    if (!ref) return;
    loading = id;
    selected.value = null;
    packJson<Level>(ref.file)
      .then((l) => {
        if (loading !== id) return;
        level.value = l;
        loadError.value = null;
      })
      .catch((e) => {
        if (loading !== id) return;
        loadError.value = `Map "${ref.name}" could not be loaded (${e.message}). Trying again…`;
        setTimeout(() => loading === id && (loading = ""), 3000); // the next snapshot tries again
      });
  });
}

/** What a unit does in an air-defence site. The radars guide the missiles, so those come first. */
export type Role = "radar" | "launcher" | "guard";
const roleOf = (spec: UnitSpec | undefined): Role => (spec?.icon === "radar" ? "radar" : spec?.icon === "sam" && (spec.eng || spec.ai_eng) ? "launcher" : "guard");
/** The order in which to take a site apart: the radar that guides the missiles, other radars, launchers, the rest. */
const rankOf = (spec: UnitSpec | undefined) => ({ radar: spec?.eng || spec?.ai_eng ? 0 : 1, launcher: 2, guard: 3 })[roleOf(spec)];

/** One of the enemy's SAM sites: what is left of it. */
export interface SamRow { si: number; name: string; kind: string; radars: boolean[]; launchers: boolean[]; state: "armed" | "blind" | "gone"; seen: boolean; reach: number }
/** All of the enemy's SAM sites, the dangerous ones first. */
export const samBoard = computed<SamRow[]>(() => {
  const v = variant.value, c = core.value, bit = eraIndex.value, enemy = enemyTeam.value;
  if (!v || !c) return [];
  const rows: SamRow[] = [];
  v.sites.forEach((site, si) => {
    const state = siteStates.value.get(si);
    if ((site.cat !== "long_sam" && site.cat !== "short_sam") || !state?.total || state.owner !== enemy) return;
    const row: SamRow = { si, name: siteName(site), kind: "", radars: [], launchers: [], state: "armed", seen: state.visible > 0, reach: 0 };
    site.units.forEach((u, slot) => {
      if (!((u.e >> bit) & 1)) return;
      const spec = c.units[u.u], role = roleOf(spec), alive = state.units.get(slot)?.[0] !== "destroyed";
      if (role === "radar") row.radars.push(alive);
      if (role !== "launcher") return;
      row.launchers.push(alive);
      row.kind ||= (spec?.s ?? spec?.n ?? "").replace(/"/g, "").replace(/ launcher$| \(TEL(AR)?\)$/i, "");
      if (alive) row.reach = Math.max(row.reach, spec?.eng ?? spec?.ai_eng ?? 0);
    });
    const armed = row.launchers.includes(true);
    row.state = !armed ? "gone" : row.radars.length && !row.radars.includes(true) ? "blind" : "armed";
    rows.push(row);
  });
  const order = { armed: 0, blind: 1, gone: 2 };
  return rows.sort((a, b) => order[a.state] - order[b.state] || b.reach - a.reach || a.si - b.si);
});

/** How far the player's point of interest is from the enemy target it is meant for. */
export interface Guide { site: number; name: string; p: [number, number]; right: number; up: number; dist: number; on: boolean; /** Targets of the chosen site that the point has not been on yet. */ left: number }
/** Farther away the point is on its way to somewhere else. */
const GUIDE_M = 3000;
const ON_TARGET_M = 15;
/** This close to a target, that is the one the player means. */
const MEANT_M = 45;
/** Targets of the chosen site the point has been on: the next one is suggested without waiting for the hit. */
const done = signal<{ site: number | null; targets: Set<string> }>({ site: null, targets: new Set() });
export const guide = computed<Guide | null>(() => {
  const s = live.value ? snapshot.value : null, v = variant.value, c = core.value;
  const point = s?.contacts.find((x) => x.kind === "poi");
  if (!v || !c || !point) return null;
  const bit = eraIndex.value, states = siteStates.value, enemy = enemyTeam.value;
  const targets = (si: number) => {
    const site = v.sites[si], state = states.get(si);
    // a ship out of sight is only roughly where it is drawn
    if (!state || state.owner !== enemy || (state.ship && state.ship.state !== "observed")) return [];
    const found: { key: string; rank: number; guide: Guide }[] = [];
    const add = (key: string, rank: number, p: [number, number], name: string) => {
      const right = p[0] - point.p[0], up = p[1] - point.p[1], dist = Math.hypot(right, up);
      found.push({ key, rank, guide: { site: si, name, p, right, up, dist, on: dist <= ON_TARGET_M, left: 0 } });
    };
    site.units.forEach((u, slot) => {
      if (!((u.e >> bit) & 1) || state.units.get(slot)?.[0] === "destroyed") return;
      const spec = c.units[u.u];
      add(`u${slot}`, rankOf(spec), state.ship?.p ?? u.p, (spec?.s ?? spec?.n ?? u.u).replace(/"/g, ""));
    });
    (site.bld ?? []).forEach((b, i) => {
      if ((b.e >> bit) & 1 && state.buildings.get(i)?.[0] !== "destroyed") add(`b${i}`, 0, b.p, c.buildings?.[b.u]?.n ?? "Building");
    });
    return found;
  };
  const nearest = (list: ReturnType<typeof targets>) => list.reduce<Guide | null>((best, t) => (t.guide.dist < (best?.dist ?? Infinity) ? t.guide : best), null);
  // a site the user clicked comes first, however far away the point still is: one target after the other
  const chosen = selected.value !== null && v.sites[selected.value] ? targets(selected.value) : [];
  if (chosen.length) {
    const seen = done.value.site === selected.value ? done.value.targets : new Set<string>();
    const open = chosen.filter((t) => !seen.has(t.key)).sort((a, b) => a.rank - b.rank || a.guide.dist - b.guide.dist);
    const close = nearest(chosen)!;
    const next = close.dist <= MEANT_M ? close : open[0]?.guide ?? close;
    return { ...next, left: open.filter((t) => t.guide !== next).length };
  }
  let best: Guide | null = null;
  v.sites.forEach((_, si) => {
    const close = nearest(targets(si));
    if (close && close.dist < (best?.dist ?? GUIDE_M)) best = close;
  });
  return best;
});
// remembers where the point has been resting
let since = 0, resting = "";
effect(() => {
  const g = guide.value, chosen = selected.value;
  untracked(() => {
    if (done.value.site !== chosen) done.value = { site: chosen, targets: new Set() };
    if (!g?.on || g.site !== chosen) return void (resting = "");
    const where = `${g.site}:${g.p}`;
    if (where !== resting) [resting, since] = [where, Date.now()];
    else if (Date.now() - since > 1200) {
      const site = variant.value?.sites[g.site], same = (p: [number, number]) => p[0] === g.p[0] && p[1] === g.p[1];
      const slot = site?.units.findIndex((u) => same(u.p)) ?? -1, house = site?.bld?.findIndex((b) => same(b.p)) ?? -1;
      const key = slot >= 0 ? `u${slot}` : `b${house}`;
      if (!done.value.targets.has(key)) done.value = { site: chosen, targets: new Set([...done.value.targets, key]) };
    }
  });
});
/** "→ 120 m  ↑ 45 m", as on the game's map: north is up. */
export function steps(g: Guide): string {
  const part = (value: number, plus: string, minus: string) => (Math.abs(value) < 3 ? "" : `${value > 0 ? plus : minus} ${Math.abs(value) < 1000 ? `${Math.round(Math.abs(value))} m` : `${(Math.abs(value) / 1000).toFixed(1)} km`}`);
  return [part(g.right, "→", "←"), part(g.up, "↑", "↓")].filter(Boolean).join("  ");
}
