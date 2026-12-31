// What a phone or tablet shows: the map, a line at the top with what matters
// this second, and a panel that slides up from below (on a tablet it stands at
// the side). Big enough to hit with a thumb, and nothing that needs a mouse.

import { computed, signal } from "@preact/signals";
import type { ComponentChildren } from "preact";
import { useEffect, useRef } from "preact/hooks";
import { core, crowds, enemyTeam, eraIndex, FILTERS, focusOn, guide, isLive, loadError, pickFilter, prefs, selected, setPref, samBoard, siteName, siteStates, snapshot, steps, variant, view, BUILDING_SLOT, type SamRow, type SiteState } from "../store";
import { command, isWeb } from "../transport";
import { line } from "../remote";
import { Pair } from "../Pair";
import { bearing, br, clock, km } from "../ui/format";
import type { Variant } from "../types";
import { awake, setAwake } from "./awake";
import { left, now } from "./live";
import { coveredBelow, following, startMap } from "./map";

type Tab = "targets" | "defence" | "convoys" | "log";
const TABS: [Tab, string][] = [["targets", "Targets"], ["defence", "Air defence"], ["convoys", "Convoys"], ["log", "Log"]];
const tab = signal<Tab>("targets");
/** The panel is pulled up. */
const open = signal(false);
const layersOpen = signal(false);

const Glyph = ({ d }: { d: string }) => <svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d={d} /></svg>;
const LOCATE = "M12 3v3m0 12v3M3 12h3m12 0h3M12 17a5 5 0 1 0 0-10 5 5 0 0 0 0 10Z";
const LAYERS = "m12 4 8 4.5-8 4.5-8-4.5L12 4Zm-8 9 8 4.5 8-4.5";

function show(si: number, v: Variant) {
  selected.value = si;
  if (v.sites[si]) focusOn(siteStates.value.get(si)?.p ?? v.sites[si].p, 0.012);
}

/** How the enemy side is doing: what is left of each kind that matters. */
const score = computed(() => {
  const v = variant.value, enemy = enemyTeam.value;
  const count = { sam: [0, 0], depot: [0, 0], strong: [0, 0] };
  v?.sites.forEach((site, si) => {
    const state = siteStates.value.get(si);
    if (!state || state.owner !== enemy) return;
    const kind = site.cat === "long_sam" || site.cat === "short_sam" ? "sam" : ["fuel_factory", "ammo_factory", "assembly_area"].includes(site.cat) ? "depot" : site.cat === "strongpoint" ? "strong" : null;
    if (!kind || (!state.total && !site.bld?.length)) return;
    count[kind][1] += 1;
    if (!state.destroyed && !state.disarmed) count[kind][0] += 1;
  });
  return count;
});

/** A simulated battle on the map that is shown (only where no app is behind the page). */
export const startDemo = () => {
  const { level, variant, era, team } = view.peek();
  open.value = false;
  following.value = true;
  command("demo_start", { level, variant, era, team, speed: 1 }).catch(() => {});
};

function Top() {
  const s = snapshot.value, c = core.value, g = guide.value, shown = view.value;
  const map = c?.levels.find((l) => l.id === shown.level)?.name;
  const era = c?.eras.find((e) => e.id === shown.era);
  // without an app behind it there is nothing to wait for: it is a map to look at
  const state = line.value === "lost" ? "The app on your PC does not answer" : isWeb ? null : line.value === "connecting" || !s ? "Connecting…" : s.link === "offline" ? "War Thunder is not running" : !isLive.value ? "Waiting for a battle" : null;
  const crowd = crowds.value[0], v = variant.value;
  return (
    <header>
      <div class="pill">
        {(!isWeb || isLive.value) && <i class={line.value === "lost" ? "off" : isLive.value ? "on" : "idle"} />}
        {state ?? <>{s?.demo && <em>Demo</em>}<b>{map ?? "Unknown map"}</b>{era && !s?.demo && <span>{br(era.br)}</span>}{isLive.value && now() !== null && <span class="num">{clock(now()!)}</span>}</>}
      </div>
      {line.value === "lost" && <p class="note">Is the app still open there, and is this device in the same Wi-Fi? Then it connects again by itself. If not, scan the code in the app once more: the PC may have a new address.</p>}
      {g && (
        <div class={`guide ${g.on ? "on" : ""}`}>
          <small>{g.name}{g.left > 0 && ` · then ${g.left} more`}</small>
          <b>{g.on ? "On target" : steps(g)}</b>
        </div>
      )}
      {!g && crowd && v && (
        <button class="crowd" onClick={() => (crowd.site !== null ? show(crowd.site, v) : focusOn(crowd.p, 0.02))}>
          <b>{crowd.count} enemies in one place</b>
          {crowd.site !== null && <span>{siteName(v.sites[crowd.site])}</span>}
        </button>
      )}
    </header>
  );
}

function Buttons() {
  const p = prefs.value, me = !!snapshot.value?.player;
  return (
    <div class="buttons">
      <button class={layersOpen.value ? "on" : ""} aria-label="What the map shows" onClick={() => (layersOpen.value = !layersOpen.value)}><Glyph d={LAYERS} /></button>
      {me && <button class={following.value ? "on" : ""} aria-label="Follow my aircraft" onClick={() => (following.value = !following.value)}><Glyph d={LOCATE} /></button>}
      {layersOpen.value && (
        <div class="layers">
          <button class={!p.show.length ? "on" : ""} onClick={() => pickFilter(null, false)}>Everything</button>
          {FILTERS.map((f) => <button key={f.id} class={p.show.includes(f.id) ? "on" : ""} onClick={() => pickFilter(f.id, true)}>{f.label}</button>)}
          <button class={p.enemyOnly ? "on" : ""} onClick={() => setPref({ enemyOnly: !p.enemyOnly })}>Enemy only</button>
          <button class={awake.value ? "on" : ""} onClick={() => setAwake(!awake.value)}>Keep the screen on</button>
          {isWeb && snapshot.value?.demo && <button onClick={() => (command("demo_stop", {}).catch(() => {}), (layersOpen.value = false))}>End the demo battle</button>}
          {matchMedia("(min-width: 900px)").matches && <a href={isWeb ? "./?full" : "./full"}>Open the full version</a>}
        </div>
      )}
    </div>
  );
}

const Nothing = ({ children }: { children: ComponentChildren }) => <p class="nothing">{children}</p>;
/** Distance and bearing from the player's aircraft. */
const away = (p: [number, number]) => {
  const me = snapshot.value?.player?.p;
  if (!me) return "";
  const dx = p[0] - me[0], dz = p[1] - me[1];
  return `${km(Math.hypot(dx, dz))} · ${bearing((Math.atan2(dx, dz) * 180) / Math.PI)}`;
};

function Targets({ v }: { v: Variant }) {
  const s = snapshot.value!;
  return (
    <>
      {!s.alerts.length && !s.opportunities.length && <Nothing>Nothing worth a strike right now.</Nothing>}
      {s.alerts.map((a) => (
        <button class={`row ${a.kind}`} key={a.id} onClick={() => show(a.site, v)}>
          <strong>{a.count}</strong>
          <b>{a.kind === "stack" ? "Convoy at an enemy site" : "Convoy at your site"}</b>
          <span>{siteName(v.sites[a.site])} · {a.phase === "now" ? "now" : `in ${clock(left(a.eta_s))}`}</span>
        </button>
      ))}
      {s.opportunities.filter((o) => o.site === null || !s.alerts.some((a) => a.site === o.site)).map((o, i) => (
        <button class="row" key={i} onClick={() => (o.site !== null ? show(o.site, v) : focusOn(o.p, 0.02))}>
          <strong>{o.count}</strong>
          <b>{o.site !== null ? siteName(v.sites[o.site]) : "Convoy on the road"}</b>
          <span>{o.convoys.length ? "with a convoy" : "fixed units"} · {away(o.p)}</span>
        </button>
      ))}
    </>
  );
}

/** What is left of a site: one mark per radar and launcher. */
export const Parts = ({ row }: { row: SamRow }) => (
  <span class="parts" title="Radars, then launchers">
    {row.radars.map((alive, i) => <i key={`r${i}`} class={`radar ${alive ? "" : "gone"}`} />)}
    {row.launchers.map((alive, i) => <i key={`l${i}`} class={alive ? "" : "gone"} />)}
  </span>
);
const STATE = { armed: "Armed", blind: "No radar left", gone: "Out of action" };

function Defence({ v }: { v: Variant }) {
  const s = snapshot.value!;
  const board = samBoard.value;
  const cues = s.cues.map((cue) => ({ ...cue, p: siteStates.value.get(cue.site)?.p ?? v.sites[cue.site].p }));
  const me = s.player?.p, far = (p: [number, number]) => (me ? Math.hypot(p[0] - me[0], p[1] - me[1]) : 0);
  return (
    <>
      <h3>Enemy SAM sites</h3>
      {board.map((row) => (
        <button class={`row sam ${row.state}`} key={row.si} onClick={() => show(row.si, v)}>
          <b>{row.name}<small>{row.kind}</small></b>
          <Parts row={row} />
          <span>{STATE[row.state]}{row.state === "armed" && ` · ${km(row.reach)}`}{row.seen && " · on the map now"}</span>
        </button>
      ))}
      <h3>Nearest to you</h3>
      {!cues.length && <Nothing>{s.player ? "No live enemy air defence is known." : "Waiting for your position."}</Nothing>}
      {cues.sort((a, b) => far(a.p) - far(b.p)).map((cue) => (
        <button class={`row ${me && far(cue.p) < cue.reach_m ? "danger" : ""}`} key={cue.site} onClick={() => show(cue.site, v)}>
          <strong>{cue.alive}/{cue.total}</strong>
          <b>{siteName(v.sites[cue.site])}</b>
          <span>{away(cue.p)} · reaches {km(cue.reach_m)}</span>
        </button>
      ))}
    </>
  );
}

function Convoys({ v }: { v: Variant }) {
  const enemy = snapshot.value!.convoys.filter((c) => c.enemy);
  return (
    <>
      {!enemy.length && <Nothing>No enemy convoy seen or expected yet.</Nothing>}
      {enemy.map((c) => (
        <button class="row" key={c.id} onClick={() => focusOn(c.p, 0.02)}>
          <strong>{c.n}</strong>
          <b>{c.kind === "armor" ? "Armoured column" : c.kind === "supply" ? "Supply convoy" : "Convoy"}</b>
          <span>{c.to !== null ? `to ${siteName(v.sites[c.to])}` : away(c.p)}{c.eta_s !== null && ` · there in ${clock(left(c.eta_s))}`}{c.state !== "observed" && " · estimated"}</span>
        </button>
      ))}
    </>
  );
}

function Log({ v }: { v: Variant }) {
  const s = snapshot.value!;
  return (
    <>
      {!s.log.length && <Nothing>Nothing yet.</Nothing>}
      {s.log.map((entry, i) => (
        <button class={`row log ${entry.kind}`} key={i} disabled={entry.site === null} onClick={() => entry.site !== null && show(entry.site, v)}>
          <strong>{entry.battle_t !== null ? clock(entry.battle_t) : "–"}</strong>
          <span>{entry.text}</span>
        </button>
      ))}
    </>
  );
}

/** What is known about one site, and the buttons to correct it. */
function Site({ si, v }: { si: number; v: Variant }) {
  const site = v.sites[si], state = siteStates.value.get(si) as SiteState, c = core.value!, bit = eraIndex.value, live = isLive.value;
  const enemy = state.owner === enemyTeam.value;
  const mark = (slots: number[] | null, destroyed: boolean | null) =>
    (slots ?? [null]).forEach((slot) => command("mark", { site: si, ...(slot !== null && { slot }), ...(destroyed !== null && { destroyed }) }).catch(() => {}));
  const groups = new Map<string, { name: string; slots: number[]; gone: number; back: number | null }>();
  const add = (id: string, name: string, slot: number, known: [string, unknown, unknown, number | null] | undefined) => {
    const group = groups.get(id) ?? groups.set(id, { name, slots: [], gone: 0, back: null }).get(id)!;
    group.slots.push(slot);
    if (known?.[0] !== "destroyed") return;
    group.gone += 1;
    group.back = known[3] ?? group.back;
  };
  site.units.forEach((u, slot) => (u.e >> bit) & 1 && add(u.u, (c.units[u.u]?.s ?? c.units[u.u]?.n ?? u.u).replace(/"/g, ""), slot, state.units.get(slot)));
  (site.bld ?? []).forEach((b, i) => (b.e >> bit) & 1 && add(b.u, c.buildings?.[b.u]?.n ?? "Building", BUILDING_SLOT + i, state.buildings.get(i)));
  return (
    <>
      <p class={`state ${state.destroyed || state.disarmed ? "dead" : ""}`}>
        <em class={enemy ? "enemy" : "friendly"}>{enemy ? "Enemy" : "Friendly"}{state.captured && ", captured"}</em>
        {state.destroyed ? (site.cat === "ship" ? "Sunk" : "Destroyed") : state.disarmed ? "All weapons destroyed" : state.alive < state.total ? `${state.total - state.alive} of ${state.total} destroyed` : "No losses seen"}
        {state.repairIn !== null && left(state.repairIn) > 0 && ` · repaired in ${clock(left(state.repairIn))}`}
        {away(state.p) && <span>{away(state.p)}</span>}
      </p>
      {[...groups].map(([id, g]) => (
        <div class={`row unit ${g.gone >= g.slots.length ? "gone" : ""}`} key={id}>
          <strong>{g.slots.length - g.gone}/{g.slots.length}</strong>
          <b>{g.name}</b>
          <span>{g.gone ? `${g.gone} destroyed${g.back !== null && left(g.back) > 0 ? ` · back in ${clock(left(g.back))}` : ""}` : "standing"}</span>
          {live && <button onClick={() => mark(g.slots, g.gone < g.slots.length)}>{g.gone < g.slots.length ? "Destroyed" : "Alive"}</button>}
        </div>
      ))}
      {live && (
        <div class="actions">
          <button onClick={() => mark(null, true)}>All destroyed</button>
          <button onClick={() => mark(null, false)}>All alive</button>
          <button onClick={() => mark(null, null)}>Clear marks</button>
        </div>
      )}
    </>
  );
}

const SIDE: Record<number, string> = { 1: "USSR & China", 2: "NATO & allies" };
/** Nothing is going on: choose what to look at. */
function Study() {
  const v = view.value, c = core.value!;
  const choose = (set: (value: string) => void) => (e: Event) => set((e.target as HTMLSelectElement).value);
  return (
    <>
      <div class="study">
        <label>Map<select value={v.level} onChange={choose((level) => setPref({ level }))}>{c.levels.map((l) => <option key={l.id} value={l.id}>{l.name}</option>)}</select></label>
        <label>Your side<select value={v.team} onChange={choose((team) => setPref({ team: Number(team) }))}>{[1, 2].map((team) => <option key={team} value={team}>{SIDE[team]}</option>)}</select></label>
        <label>Battle rating<select value={v.era} onChange={choose((era) => setPref({ era }))}>{c.eras.map((e) => <option key={e.id} value={e.id}>{br(e.br)}</option>)}</select></label>
      </div>
      <Nothing>Tap a site on the map to see what stands there.{!isWeb && " When a battle starts, everything here comes alive."}</Nothing>
      {isWeb && <button class="wide" onClick={startDemo}>Watch a demo battle</button>}
    </>
  );
}

function Panel() {
  const ref = useRef<HTMLElement>(null);
  const v = variant.value, si = selected.value, s = snapshot.value;
  const site = si !== null ? v?.sites[si] : null;
  const pulled = open.value || !!site;
  // the map keeps what matters above the panel
  useEffect(() => {
    const element = ref.current!;
    const measure = () => {
      const below = matchMedia("(min-width: 700px)").matches ? 0 : Math.min(innerHeight * 0.5, innerHeight - element.getBoundingClientRect().top);
      if (Math.abs(below - coveredBelow.peek()) > 4) coveredBelow.value = below;
    };
    measure();
    const timer = setTimeout(measure, 260);
    addEventListener("resize", measure);
    return () => (clearTimeout(timer), removeEventListener("resize", measure));
  }, [pulled]);
  // a swipe on the top edge opens and closes it
  const swipe = useRef<number | null>(null);
  const close = () => (selected.value = null, open.value = false);
  const end = (e: PointerEvent) => {
    const by = swipe.current === null ? 0 : e.clientY - swipe.current;
    swipe.current = null;
    if (by > 24) close();
    else if (by < -24) open.value = true;
    else if (!(e.target as HTMLElement).closest("button")) pulled ? close() : (open.value = true);
  };
  const { sam, depot, strong } = score.value;
  return (
    <section class={`panel ${pulled ? "open" : ""}`} ref={ref}>
      <div class="grip" onPointerDown={(e) => ((swipe.current = e.clientY), (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId))} onPointerUp={end} onPointerCancel={() => (swipe.current = null)}>
        <i />
        {site ? (
          <h2>{siteName(site)}</h2>
        ) : (
          <dl>
            <div><dt>SAM sites</dt><dd>{sam[0]}<small>/{sam[1]}</small></dd></div>
            <div><dt>Depots</dt><dd>{depot[0]}<small>/{depot[1]}</small></dd></div>
            <div><dt>Strongpoints</dt><dd>{strong[0]}<small>/{strong[1]}</small></dd></div>
          </dl>
        )}
      </div>
      {site && <button class="close" onClick={close}>Close</button>}
      {!site && (
        <nav>
          {TABS.map(([id, text]) => <button key={id} class={tab.value === id && pulled ? "on" : ""} onClick={() => ((tab.value = id), (open.value = true))}>{text}{id === "targets" && !!s?.alerts.length && <i>{s.alerts.length}</i>}</button>)}
        </nav>
      )}
      <div class="body">
        {!v || (!s && !isWeb) ? null : site ? <Site si={si!} v={v} /> : !isLive.value ? <Study />
          : tab.value === "targets" ? <Targets v={v} /> : tab.value === "defence" ? <Defence v={v} /> : tab.value === "convoys" ? <Convoys v={v} /> : <Log v={v} />}
      </div>
    </section>
  );
}

function Ground() {
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => startMap(host.current!), []);
  return <div class="map" ref={host} />;
}

export function PhoneApp({ children }: { children?: ComponentChildren }) {
  if (line.value === "key") return <Pair />;
  return (
    <main onPointerDownCapture={(e) => layersOpen.value && !(e.target as HTMLElement).closest(".buttons") && (layersOpen.value = false)}>
      <Ground />
      <Top />
      <Buttons />
      <Panel />
      {children}
      {loadError.value && <p class="note error">{loadError.value}</p>}
    </main>
  );
}
