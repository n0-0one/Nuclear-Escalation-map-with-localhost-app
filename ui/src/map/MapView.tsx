// The map. From back to front: the game's picture, roads and grid, terrain
// cover, alert glows, and a canvas with everything live on top. The picture,
// the cover and the glows are moved by the graphics card; the two canvases are
// redrawn only when the camera moves or the data changes. A quiet map therefore
// costs next to nothing, which matters with a game running next to it.

import { useEffect, useRef } from "preact/hooks";
import { effect, signal } from "@preact/signals";
import { isWeb, packJson } from "../transport";
import { convoysShown, core, crowds, enemyTeam, eraIndex, focusOn, focusRequest, guide, hoverAt, hovered, hoveredBuilding, hoveredCluster, hoveredConvoy, hoveredUnit, isLive, level, prefs, selected, setPref, siteName, siteShown, siteStates, snapshot, variant, viewVariant } from "../store";
import { buildingIcon, iconBitmap, iconVersion, loadIcons, SITE_ICON } from "./icons";
import type { Level, RoadLines, Site, V2 } from "../types";
import { spread, type Item } from "./spread";
import { clearCover, coverCanvas, coverVersion, forgetCover, loadTerrain, requestCover, terrainReady } from "./cover";
import { graphicsLost, reportProblem } from "../health";
import { COLOR, FONT, drawChevron, drawRunwayMark, drawSite, drawSiteMarks, isMinor, label, rgba, sideColor } from "./symbols";
import { gammaOf, loadPicture, pictureSource, placePicture, toneOf, type Picture } from "./picture";
import { outline, type Arc, type Circle } from "./reach";
import { placeGlows, type Glow } from "./glows";

interface Camera { x: number; z: number; ppm: number }

/**
 * Closer than this (screen pixels per metre), every vehicle and building is drawn on its own.
 * The whole map is at about 0.007 and one click of the mouse wheel is a factor of 1.4, so
 * "normal" takes three clicks. Further out than 0.012 neighbouring sites would run together.
 */
const DETAIL_PPM = { early: 0.012, normal: 0.018, late: 0.045 };
/** From here on there is room for the finer marks: where exactly each vehicle stands, and which ones the game shows. */
const FINE_PPM = 0.06;
const detailPpm = () => DETAIL_PPM[prefs.value.vehicles] ?? DETAIL_PPM.normal;
const MAX_PPM = 1.2;
const TURN = Math.PI * 2;
const calm = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Close up, a site keeps its own symbol above its vehicles, unless it is only one vehicle. */
const hasOwnSymbol = (site: Site, total: number) =>
  site.cat === "airfield" || site.cat === "ship" || (!isMinor(site.cat) && (total > 1 || (total > 0 && !!site.bld?.length)));

export function reachOf(unitId: string): number {
  const spec = core.value?.units[unitId];
  return spec ? spec.eng ?? spec.ai_eng ?? spec.gun ?? 0 : 0;
}

/** Something drawn on the map that the pointer can rest on. A lower kind wins over a higher one. */
const enum On { Building, Vehicle, Site, Column }
interface Hit { on: On; x: number; y: number; reach: number; site: number; index: number }

/** Roads for drawing, with a bounding box each so off-screen ones cost nothing. */
interface Line { pts: number[]; box: [number, number, number, number] }
interface Roads { id: string; shown: { c: [number, number, number]; w: number; lines: Line[] }[]; extra: Line[] }

function boxed(pts: number[]): Line {
  const box: Line["box"] = [Infinity, Infinity, -Infinity, -Infinity];
  for (let i = 0; i + 1 < pts.length; i += 2) {
    box[0] = Math.min(box[0], pts[i]);
    box[1] = Math.min(box[1], pts[i + 1]);
    box[2] = Math.max(box[2], pts[i]);
    box[3] = Math.max(box[3], pts[i + 1]);
  }
  return { pts, box };
}

export function MapView({ onCursor }: { onCursor?: (world: V2 | null) => void }) {
  const wrap = useRef<HTMLDivElement>(null);
  const pictureRef = useRef<HTMLDivElement>(null);
  const baseRef = useRef<HTMLCanvasElement>(null);
  const coverRef = useRef<HTMLDivElement>(null);
  const glowRef = useRef<HTMLDivElement>(null);
  const liveRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const host = wrap.current!, base = baseRef.current!, live = liveRef.current!;
    const bctx = base.getContext("2d")!, ctx = live.getContext("2d")!;
    const cam: Camera = { x: 0, z: 0, ppm: 0.004 };
    let width = 1, height = 1, dpr = 1;
    /** Window pixels per symbol pixel: the symbol size setting. Symbols are drawn as if it were 1. */
    let unit = 1;
    let picture: Picture | null = null;
    let roads: Roads | null = null;
    let fitted = "", loadingPicture = "", loadingRoads = "";
    /** How often the graphics had been lost when the picture and the cover were last made. */
    let losses = 0, coverLosses = 0;
    /** Goes up when the map picture has to be tried again. */
    const again = signal(0);
    let baseDirty = true, liveDirty = true, frame = 0, lastFrame = 0;
    /** A wheel zoom that is still gliding to its target, around the pointer. */
    let zooming: { ppm: number; px: number; py: number } | null = null;
    /** A flight to a place the user asked for. */
    let flight: { from: Camera; to: Camera; start: number; ms: number } | null = null;
    /** Everything drawn at the last paint that reacts to the pointer (symbol pixels). */
    let hits: Hit[] = [];
    /** Sites merged into one symbol at the last paint: anchor site, its members and where it was drawn. */
    let clusters: { si: number; members: number[]; x: number; y: number }[] = [];
    /** Close-up layout: how far each symbol sits from its true position, so that none overlap.
     *  Ids: "u:site:slot" vehicles, "b:site:index" buildings, "s:site" the site itself. */
    let layout = new Map<string, V2>();
    let layoutKey = "";

    // window pixels
    const sx = (wx: number) => (wx - cam.x) * cam.ppm + width / 2;
    const sy = (wz: number) => (cam.z - wz) * cam.ppm + height / 2;
    const toWorld = (px: number, py: number): V2 => [(px - width / 2) / cam.ppm + cam.x, cam.z - (py - height / 2) / cam.ppm];
    // symbol pixels
    const lx = (wx: number) => sx(wx) / unit;
    const ly = (wz: number) => sy(wz) / unit;
    const spotOf = (id: string, p: readonly [number, number]): V2 => {
      const offset = layout.get(id);
      return [lx(p[0]) + (offset?.[0] ?? 0), ly(p[1]) + (offset?.[1] ?? 0)];
    };

    // ------------------------------------------------------------- camera
    let saveTimer = 0;
    const saveSoon = () => {
      clearTimeout(saveTimer);
      saveTimer = window.setTimeout(() => {
        const l = level.value;
        if (!l) return;
        try {
          localStorage.setItem(`ntl.camera.${l.id}`, JSON.stringify([Math.round(cam.x), Math.round(cam.z), cam.ppm]));
        } catch {
          /* storage unavailable */
        }
      }, 600);
    };
    const restoreCamera = (l: Level): boolean => {
      try {
        const saved = JSON.parse(localStorage.getItem(`ntl.camera.${l.id}`) || "null");
        if (Array.isArray(saved) && saved.length === 3 && saved.every((n) => Number.isFinite(n))) {
          [cam.x, cam.z, cam.ppm] = saved;
          return true;
        }
      } catch {
        /* nothing saved */
      }
      return false;
    };
    const fit = (l: Level) => {
      const [x0, z0, x1, z1] = l.bounds;
      cam.x = (x0 + x1) / 2;
      cam.z = (z0 + z1) / 2;
      cam.ppm = (Math.min(width, height) / Math.max(x1 - x0, z1 - z0)) * 2.4;
      // start on the part of the map where the action is
      const v = variant.value;
      if (v && v.sites.length) {
        const xs = v.sites.map((s) => s.p[0]), zs = v.sites.map((s) => s.p[1]);
        const [ax, bx, az, bz] = [Math.min(...xs), Math.max(...xs), Math.min(...zs), Math.max(...zs)];
        cam.x = (ax + bx) / 2;
        cam.z = (az + bz) / 2;
        cam.ppm = Math.min(width / (bx - ax + 12000), height / (bz - az + 12000));
      }
    };
    const clampZoom = (ppm: number) => {
      const l = level.value;
      const span = l ? Math.max(l.bounds[2] - l.bounds[0], l.bounds[3] - l.bounds[1]) : 131072;
      return Math.min(MAX_PPM, Math.max((Math.min(width, height) / span) * 0.8, ppm));
    };
    const clamp = () => {
      const l = level.value;
      if (!l) return;
      cam.ppm = clampZoom(cam.ppm);
      cam.x = Math.min(l.bounds[2], Math.max(l.bounds[0], cam.x));
      cam.z = Math.min(l.bounds[3], Math.max(l.bounds[1], cam.z));
    };
    const flyTo = (x: number, z: number, ppm: number) => {
      zooming = null;
      flight = { from: { ...cam }, to: { x, z, ppm: clampZoom(ppm) }, start: 0, ms: calm() ? 1 : 320 };
      invalidate(true);
    };
    /** Moves the camera one frame further along; true while there is more to come. */
    const glide = (time: number): boolean => {
      const step = Math.min(50, Math.max(1, time - lastFrame));
      if (flight) {
        flight.start ||= time;
        const t = Math.min(1, (time - flight.start) / flight.ms), eased = 1 - (1 - t) ** 3;
        const { from, to } = flight;
        cam.ppm = from.ppm * (to.ppm / from.ppm) ** eased;
        cam.x = from.x + (to.x - from.x) * eased;
        cam.z = from.z + (to.z - from.z) * eased;
        if (t >= 1) flight = null;
      } else if (zooming) {
        const under = toWorld(zooming.px, zooming.py);
        const left = Math.log(zooming.ppm / cam.ppm);
        const there = Math.abs(left) < 0.003 || calm();
        cam.ppm = there ? zooming.ppm : cam.ppm * Math.exp(left * (1 - Math.exp(-step / 45)));
        const after = toWorld(zooming.px, zooming.py);
        cam.x += under[0] - after[0];
        cam.z += under[1] - after[1];
        if (there) zooming = null;
      } else {
        return false;
      }
      clamp();
      baseDirty = liveDirty = true;
      if (!flight && !zooming) saveSoon();
      return !!(flight || zooming);
    };

    const invalidate = (all = false) => {
      if (all) baseDirty = true;
      liveDirty = true;
      if (!frame) frame = requestAnimationFrame(paint);
    };
    const resize = () => {
      const rect = host.getBoundingClientRect();
      width = Math.max(1, rect.width);
      height = Math.max(1, rect.height);
      dpr = Math.min(3, window.devicePixelRatio || 1);
      for (const canvas of [base, live]) {
        canvas.width = Math.round(width * dpr);
        canvas.height = Math.round(height * dpr);
      }
      invalidate(true);
    };

    // ------------------------------------------- picture, roads and grid
    const paintBase = () => {
      const l = level.value;
      bctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      bctx.clearRect(0, 0, width, height);
      if (!l) return;
      const [x0, z0, x1, z1] = l.bounds;
      const left = sx(x0), top = sy(z1), w = (x1 - x0) * cam.ppm, h = (z1 - z0) * cam.ppm;
      const shown = picture?.id === l.id ? picture : null;
      if (shown) placePicture(shown, left, top, w, dpr);
      const cover = coverCanvas();
      if (cover) cover.style.transform = `translate(${left}px, ${top}px) scale(${w / cover.width}, ${h / cover.height})`;
      if (shown && roads?.id === l.id) paintRoads(l, roads, w / shown.size);
      if (prefs.value.layers.grid && l.grid_step) {
        const [gx, gz] = l.grid_step;
        bctx.strokeStyle = "rgba(233,236,238,0.10)";
        bctx.lineWidth = 1;
        bctx.beginPath();
        for (let x = x0; x <= x1 + 1; x += gx) {
          const px = Math.round(sx(x)) + 0.5;
          if (px < 0 || px > width) continue;
          bctx.moveTo(px, Math.max(0, top));
          bctx.lineTo(px, Math.min(height, top + h));
        }
        for (let z = z1; z >= z0 - 1; z -= gz) {
          const py = Math.round(sy(z)) + 0.5;
          if (py < 0 || py > height) continue;
          bctx.moveTo(Math.max(0, left), py);
          bctx.lineTo(Math.min(width, left + w), py);
        }
        bctx.stroke();
        if (gx * cam.ppm > 46) {
          bctx.font = `600 11px ${FONT}`;
          bctx.fillStyle = "rgba(242,242,247,0.3)";
          bctx.textBaseline = "top";
          for (let x = x0, i = 0; x < x1; x += gx, i++) {
            const px = sx(x);
            if (px < -60 || px > width) continue;
            for (let z = z1, j = 0; z > z0 && j < 26; z -= gz, j++) {
              const py = sy(z);
              if (py > -20 && py < height) bctx.fillText(`${String.fromCharCode(65 + j)}${i + 1}`, px + 4, py + 3);
            }
          }
        }
      }
      bctx.strokeStyle = "rgba(233,236,238,0.25)";
      bctx.lineWidth = 1;
      bctx.strokeRect(Math.round(left) + 0.5, Math.round(top) + 0.5, w, h);
    };

    /** Draws a set of roads as one path. */
    const traceRoads = (set: Line[]) => {
      const [wx0, wz1] = toWorld(-60, -60), [wx1, wz0] = toWorld(width + 60, height + 60);
      bctx.beginPath();
      for (const { pts, box } of set) {
        if (box[2] < wx0 || box[0] > wx1 || box[3] < wz0 || box[1] > wz1) continue;
        bctx.moveTo(sx(pts[0]), sy(pts[1]));
        for (let i = 2; i + 1 < pts.length; i += 2) bctx.lineTo(sx(pts[i]), sy(pts[i + 1]));
      }
    };
    /**
     * The game's map picture has 32-64 m per pixel, so close up its roads turn
     * into staircases. They are redrawn from the level's road network in the
     * picture's own colour and width. Roads the picture leaves out follow as
     * thin dashed tracks.
     */
    const paintRoads = (l: Level, set: Roads, scale: number) => {
      const metres = (l.bounds[2] - l.bounds[0]) / picture!.size;
      bctx.save();
      bctx.lineJoin = "round";
      if (scale > 1.3) {
        bctx.lineCap = "round";
        bctx.globalAlpha = Math.min(1, (scale - 1.3) / 0.8);
        for (const kind of set.shown) {
          traceRoads(kind.lines);
          bctx.strokeStyle = `rgb(${kind.c.join()})`;
          // a little wider than drawn, to cover the picture's steps
          bctx.lineWidth = (kind.w + metres * 0.5) * cam.ppm;
          bctx.stroke();
        }
        bctx.globalAlpha = 1;
      }
      if (prefs.value.layers.tracks && set.extra.length) {
        const soft = Math.min(1, Math.max(0.45, scale / 2));
        const wide = Math.min(5, Math.max(1, 26 * cam.ppm));
        bctx.lineCap = "butt";
        traceRoads(set.extra);
        bctx.strokeStyle = `rgba(28, 24, 18, ${0.5 * soft})`;
        bctx.lineWidth = wide + 1.6;
        bctx.stroke();
        bctx.setLineDash([Math.max(4, wide * 2.6), Math.max(2.5, wide * 1.4)]);
        bctx.strokeStyle = `rgba(214, 192, 148, ${0.95 * soft})`;
        bctx.lineWidth = wide;
        bctx.stroke();
        bctx.setLineDash([]);
      }
      bctx.restore();
    };

    // -------------------------------------------------- everything on top
    const polyline = (flat: number[]) => {
      ctx.beginPath();
      for (let i = 0; i + 1 < flat.length; i += 2) {
        if (i === 0) ctx.moveTo(lx(flat[i]), ly(flat[i + 1]));
        else ctx.lineTo(lx(flat[i]), ly(flat[i + 1]));
      }
    };
    /** Weapon reach per side with its outline, worked out again only when a circle changed. */
    interface Reach { circles: (Circle & { si: number; minor: boolean })[]; arcs: Arc[][]; key: string }
    const reach: Record<"friendly" | "enemy", Reach> = { friendly: { circles: [], arcs: [], key: "" }, enemy: { circles: [], arcs: [], key: "" } };

    const paintLive = () => {
      unit = prefs.value.symbolScale || 1;
      const ppm = cam.ppm / unit, w = width / unit, h = height / unit;
      ctx.setTransform(dpr * unit, 0, 0, dpr * unit, 0, 0);
      ctx.clearRect(0, 0, w, h);
      ctx.lineCap = "butt"; // symbols set round ends; runways and dashes need square ones
      ctx.lineJoin = "miter";
      hits = [];
      const glowing: Glow[] = [];
      const v = variant.value, c = core.value, l = level.value;
      if (!v || !c || !l) {
        placeGlows(glowRef.current!, glowing);
        return;
      }
      const layers = prefs.value.layers;
      const bit = eraIndex.value;
      const enemy = enemyTeam.value;
      const states = siteStates.value;
      const snap = isLive.value ? snapshot.value : null;
      // units a reported kill can still be: site -> slots
      const suspects = new Map<number, Set<number>>();
      for (const sus of snap?.suspects ?? []) for (const [si, slot] of sus.units) (suspects.get(si) ?? suspects.set(si, new Set()).get(si)!).add(slot);
      const maybeMark = (x: number, y: number) => {
        ctx.save();
        ctx.beginPath();
        ctx.arc(x, y, 6.5, 0, TURN);
        ctx.fillStyle = COLOR.amber;
        ctx.fill();
        ctx.fillStyle = COLOR.panel;
        ctx.font = "700 10px -apple-system, system-ui, sans-serif";
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText("?", x, y + 0.5);
        ctx.restore();
      };
      /** The site the user is looking at: under the pointer, one of its vehicles, or selected. */
      const inFocus = (si: number) => si === hovered.value || si === selected.value || hoveredUnit.value?.site === si;
      const onScreen = (x: number, y: number, pad = 40) => x > -pad && y > -pad && x < w + pad && y < h + pad;
      const detail = cam.ppm > detailPpm(); // individual vehicles and buildings get room of their own
      const showConvoys = convoysShown.value, enemyOnly = prefs.value.enemyOnly;
      const ownerOf = (si: number) => states.get(si)?.owner ?? v.sites[si].team;

      // --- weapon reach of live air defences, merged into one envelope per side
      if (layers.rings) {
        const found: Record<"friendly" | "enemy", Reach["circles"]> = { friendly: [], enemy: [] };
        v.sites.forEach((site, si) => {
          const state = states.get(si);
          if (!siteShown(site, si) || (site.moves && site.cat !== "ship") || state?.ship?.destroyed) return;
          let far = 0, radar = 0;
          site.units.forEach((u, slot) => {
            if (!((u.e >> bit) & 1) || state?.units.get(slot)?.[0] === "destroyed") return;
            far = Math.max(far, reachOf(u.u), u.tr ?? 0);
            radar = Math.max(radar, c.units[u.u]?.det ?? 0);
          });
          const here = state?.p ?? site.p, isEnemy = ownerOf(si) === enemy;
          if (far > 0) found[isEnemy ? "enemy" : "friendly"].push({ x: here[0], z: here[1], r: far, si, minor: isMinor(site.cat) });
          if (layers.radar && radar > 0 && isEnemy) {
            ctx.beginPath();
            ctx.arc(lx(here[0]), ly(here[1]), radar * ppm, 0, TURN);
            ctx.strokeStyle = rgba(COLOR.unknown, 0.2);
            ctx.lineWidth = 1;
            ctx.setLineDash([2, 6]);
            ctx.stroke();
            ctx.setLineDash([]);
          }
        });
        const covered = layers.cover && terrainReady.value === l.id && !!coverCanvas();
        for (const side of ["friendly", "enemy"] as const) {
          const known = reach[side], circles = found[side];
          const key = circles.map((o) => `${o.x},${o.z},${o.r}`).join(";");
          if (key !== known.key) {
            known.key = key;
            known.arcs = outline(circles);
          }
          known.circles = circles;
          if (!circles.length) continue;
          const color = sideColor(side === "enemy");
          const visible = (o: Circle) => {
            const px = lx(o.x), py = ly(o.z), r = o.r * ppm;
            return px + r > 0 && py + r > 0 && px - r < w && py - r < h;
          };
          // The covered area as one flat tint (one path: overlaps do not add up). Terrain cover replaces it.
          if (!(covered && side === "enemy")) {
            ctx.beginPath();
            for (const o of circles) {
              if (!visible(o)) continue;
              const px = lx(o.x), py = ly(o.z), r = o.r * ppm;
              ctx.moveTo(px + r, py);
              ctx.arc(px, py, r, 0, TURN);
            }
            ctx.fillStyle = rgba(color, side === "enemy" ? 0.09 : 0.035);
            ctx.fill();
          }
          ctx.beginPath();
          circles.forEach((o, i) => {
            if (!visible(o)) return;
            const px = lx(o.x), py = ly(o.z), r = o.r * ppm;
            for (const [from, to] of known.arcs[i]) {
              ctx.moveTo(px + Math.cos(from) * r, py - Math.sin(from) * r);
              ctx.arc(px, py, r, -from, -to, true);
            }
          });
          ctx.strokeStyle = rgba(color, side === "enemy" ? 0.8 : 0.4);
          ctx.lineWidth = 2;
          ctx.stroke();
          // The site under the cursor or selected shows its own ring.
          for (const o of circles) {
            if (o.si !== selected.value && o.si !== hovered.value) continue;
            ctx.beginPath();
            ctx.arc(lx(o.x), ly(o.z), o.r * ppm, 0, TURN);
            ctx.strokeStyle = rgba(color, 0.9);
            ctx.lineWidth = 1.5;
            ctx.setLineDash(o.minor ? [3, 4] : []);
            ctx.stroke();
            ctx.setLineDash([]);
          }
        }
      }

      // --- runways and ship routes
      v.sites.forEach((site, si) => {
        if (!site.rw?.length && !site.route) return;
        if (!siteShown(site)) return;
        const color = sideColor(ownerOf(si) === enemy);
        for (const rw of site.rw ?? []) {
          if (site.cat === "airfield") {
            ctx.beginPath();
            ctx.moveTo(lx(rw[0]), ly(rw[1]));
            ctx.lineTo(lx(rw[2]), ly(rw[3]));
            ctx.strokeStyle = rgba(color, 0.85);
            ctx.lineWidth = Math.max(2, rw[4] * ppm);
            ctx.stroke();
            continue;
          }
          // a depot's concrete pad (the game stores it like a runway): a faint footprint, close up only
          if (rw[4] * ppm < 14) continue;
          const dx = rw[2] - rw[0], dz = rw[3] - rw[1], len = Math.hypot(dx, dz) || 1;
          const nx = (-dz / len) * (rw[4] / 2), nz = (dx / len) * (rw[4] / 2);
          ctx.beginPath();
          ctx.moveTo(lx(rw[0] + nx), ly(rw[1] + nz));
          ctx.lineTo(lx(rw[2] + nx), ly(rw[3] + nz));
          ctx.lineTo(lx(rw[2] - nx), ly(rw[3] - nz));
          ctx.lineTo(lx(rw[0] - nx), ly(rw[1] - nz));
          ctx.closePath();
          ctx.fillStyle = rgba(color, 0.1);
          ctx.fill();
          ctx.strokeStyle = rgba(color, 0.45);
          ctx.lineWidth = 1;
          ctx.setLineDash([4, 3]);
          ctx.stroke();
          ctx.setLineDash([]);
        }
        if (site.route && inFocus(si) && site.units.some((u) => (u.e >> bit) & 1)) {
          polyline(site.route.pts);
          if (site.route.closed) ctx.closePath();
          ctx.strokeStyle = rgba(color, 0.3);
          ctx.lineWidth = 1;
          ctx.setLineDash([6, 5]);
          ctx.stroke();
          ctx.setLineDash([]);
        }
      });

      // --- convoy roads ahead and uncertainty bands
      if (snap && showConvoys) {
        for (const convoy of snap.convoys) {
          if (!convoy.enemy && enemyOnly) continue;
          const color = sideColor(convoy.enemy), lit = convoy.id === hoveredConvoy.value;
          if (convoy.ahead.length >= 4 && (layers.routes || lit)) {
            polyline(convoy.ahead);
            ctx.strokeStyle = rgba(color, lit ? 0.9 : convoy.state === "scheduled" ? 0.25 : 0.5);
            ctx.lineWidth = lit ? 2.25 : 1.25;
            ctx.setLineDash(lit ? [7, 4] : [2, 4]);
            ctx.stroke();
            ctx.setLineDash([]);
          }
          if (convoy.band.length >= 4 && convoy.enemy) {
            polyline(convoy.band);
            ctx.strokeStyle = rgba(COLOR.amber, convoy.state === "scheduled" ? 0.2 : 0.38);
            ctx.lineWidth = 9;
            ctx.lineCap = "round";
            ctx.stroke();
            ctx.lineCap = "butt";
          }
        }
      }

      // --- alerts: a column at a site, and many vehicles in one place
      if (snap) {
        const warn = (p: V2, metres: number, amber: boolean, strong: boolean, text: string) => {
          const px = lx(p[0]), py = ly(p[1]), r = Math.max(metres * ppm, 16), tone = amber ? COLOR.amber : COLOR.hostile;
          if (!onScreen(px, py, r)) return;
          glowing.push({ x: px * unit, y: py * unit, r: r * unit, tone: amber ? "amber" : "red", strong });
          ctx.beginPath();
          ctx.arc(px, py, r, 0, TURN);
          ctx.strokeStyle = rgba(tone, 0.75);
          ctx.lineWidth = 1.5;
          ctx.setLineDash(strong ? [] : [5, 4]);
          ctx.stroke();
          ctx.setLineDash([]);
          label(ctx, text, px, py - r - 15, tone, 11);
        };
        for (const alert of snap.alerts) {
          const text = alert.phase === "now" ? `${alert.count} vehicles` : `in ${Math.floor(alert.eta_s / 60)}:${String(Math.round(alert.eta_s % 60)).padStart(2, "0")}`;
          warn(alert.p, alert.r, alert.kind === "stack", alert.phase === "now", text);
        }
        for (const crowd of crowds.value) {
          // a column already glowing at this site says the same
          if (snap.alerts.some((a) => a.phase === "now" && Math.hypot(a.p[0] - crowd.p[0], a.p[1] - crowd.p[1]) < crowd.r * 2)) continue;
          warn(crowd.p, crowd.r, true, true, `${crowd.count} vehicles`);
        }
      }
      placeGlows(glowRef.current!, glowing);

      // --- sites
      const style = prefs.value.iconStyle;
      const order = v.sites.map((_, i) => i).sort((a, b) => Number(isMinor(v.sites[b].cat)) - Number(isMinor(v.sites[a].cat)));
      const hoverUnit = hoveredUnit.value;
      const sharp = dpr * unit;
      /** Draws one game symbol centred at x, y; false while it is still loading. */
      const symbol = (type: string, x: number, y: number, size: number, isEnemy: boolean, dead: boolean) => {
        if (style === "simple") return false;
        const bitmap = iconBitmap(style, type, isEnemy, dead, size, sharp);
        if (!bitmap) return false;
        // whole device pixels keep it crisp
        const left = Math.round(x * sharp - bitmap.width / 2) / sharp, top = Math.round(y * sharp - bitmap.height / 2) / sharp;
        ctx.drawImage(bitmap, left, top, bitmap.width / sharp, bitmap.height / sharp);
        return true;
      };
      /** A symbol moved out of a crowd stays tied to its real place. */
      const leader = (x: number, y: number, tx: number, ty: number) => {
        if (cam.ppm < FINE_PPM || Math.hypot(tx - x, ty - y) < 11) return;
        ctx.beginPath();
        ctx.moveTo(x, y);
        ctx.lineTo(tx, ty);
        ctx.strokeStyle = rgba(COLOR.ink, 0.4);
        ctx.lineWidth = 1;
        ctx.stroke();
        ctx.beginPath();
        ctx.arc(x, y, 1.5, 0, TURN);
        ctx.fillStyle = rgba(COLOR.ink, 0.7);
        ctx.fill();
      };
      const cross = (x: number, y: number, r: number) => {
        ctx.beginPath();
        ctx.moveTo(x - r, y - r);
        ctx.lineTo(x + r, y + r);
        ctx.moveTo(x + r, y - r);
        ctx.lineTo(x - r, y + r);
        ctx.strokeStyle = COLOR.hostile;
        ctx.lineWidth = 2.25;
        ctx.stroke();
      };
      // At a distance, sites that would overlap merge into one symbol with a count;
      // they come apart as you zoom in.
      const merged = new Map<number, number[]>();
      const hidden = new Set<number>();
      clusters = [];
      if (!detail) {
        const weight = (si: number) => {
          const site = v.sites[si], state = states.get(si)!;
          // a coastal battery is shown by a launcher, not by its air-defence escort
          const escort = site.cat === "coastal" && /_aa$/.test(site.id) ? -50 : 0;
          return (isMinor(site.cat) ? 0 : 1000) + (si === selected.value ? 500 : 0) + (state.owner === enemy ? 100 : 0) + state.total + escort;
        };
        const drawable = order.filter((si) => {
          const site = v.sites[si], state = states.get(si);
          if (site.cat === "radar_pad" || !siteShown(site, si) || !state || (state.total === 0 && site.cat !== "airfield")) return false;
          return onScreen(lx(state.p[0]), ly(state.p[1]));
        });
        drawable.sort((a, b) => weight(b) - weight(a));
        for (const si of drawable) {
          const state = states.get(si)!;
          const x = lx(state.p[0]), y = ly(state.p[1]);
          const near = clusters.find((cl) => Math.hypot(cl.x - x, cl.y - y) < 26);
          if (near) {
            near.members.push(si);
            hidden.add(si);
          } else {
            clusters.push({ si, members: [si], x, y });
          }
        }
        for (const cl of clusters) merged.set(cl.si, cl.members);
      }
      const clusterHover = hoveredCluster.value;
      // Symbols are smaller where vehicles first appear and full size a little closer in.
      const closer = Math.min(1, Math.max(0, (cam.ppm - 0.02) / 0.14));
      const grow = (small: number, full: number) => Math.round(small + (full - small) * closer);
      const unitSize = grow(15, 22), buildingSize = grow(18, 26), siteSize = grow(21, 28);
      if (detail) {
        const key = `${l.id}:${v.id}:${bit}:${ppm.toPrecision(5)}:${unitSize}:${prefs.value.show.join()}:${enemyOnly ? enemy : 0}`;
        if (key !== layoutKey) {
          layoutKey = key;
          const items: Item[] = [];
          // launchers before escorts, so a battery reads left to right
          const last = (si: number, u: string) => Number(/_aa$/.test(v.sites[si].id) || c.units[u]?.it === "spaa");
          v.sites.forEach((site, si) => {
            const state = states.get(si);
            if (site.cat === "radar_pad" || !siteShown(site, si) || !state || site.cat === "ship") return;
            site.units.forEach((u, slot) => (u.e >> bit) & 1 && items.push({ id: `u:${si}:${slot}`, p: u.p, r: unitSize / 2 + 0.5, weight: last(si, u.u) ? 0.9 : 1 }));
            (site.bld ?? []).forEach((b, index) => (b.e >> bit) & 1 && items.push({ id: `b:${si}:${index}`, p: b.p, r: buildingSize / 2, weight: 3 }));
            if (hasOwnSymbol(site, state.total)) items.push({ id: `s:${si}`, p: site.p, r: siteSize / 2, want: site.cat === "airfield" ? undefined : [0, -siteSize * 1.05], weight: site.cat === "airfield" ? 6 : 2 });
          });
          items.sort((a, b) => (a.weight === 0.9 ? 1 : 0) - (b.weight === 0.9 ? 1 : 0));
          layout = spread(items, ppm);
        }
      }
      for (const si of order) {
        const site = v.sites[si];
        if (site.cat === "radar_pad" || !siteShown(site, si) || hidden.has(si)) continue;
        const state = states.get(si)!;
        if (state.total === 0 && site.cat !== "airfield") continue;
        const isEnemy = state.owner === enemy;
        const px = lx(state.p[0]), py = ly(state.p[1]);
        const out = state.destroyed || state.disarmed;
        // close up, a site's vehicles can be on screen while its middle is not
        if (!onScreen(px, py, detail ? 2500 * ppm + 60 : 40)) continue;
        const minor = isMinor(site.cat);
        const size = (minor ? 6.5 : 11) * (detail ? 0.85 : 1);
        let soonest: number | null = null;
        for (const u of state.units.values()) {
          if (u[0] === "destroyed" && u[3] !== null && u[3] > 0) soonest = soonest === null ? u[3] : Math.min(soonest, u[3]);
        }

        if (detail) {
          // the depot's buildings: fuel tanks, ammo store, tank garage
          const hoverBld = hoveredBuilding.value;
          (site.bld ?? []).forEach((b, index) => {
            if (!((b.e >> bit) & 1)) return;
            const [bx, by] = spotOf(`b:${si}:${index}`, b.p);
            leader(lx(b.p[0]), ly(b.p[1]), bx, by);
            hits.push({ on: On.Building, x: bx, y: by, reach: 16, site: si, index });
            const down = state.buildings.get(index)?.[0] === "destroyed" || (state.destroyed && !state.buildings.has(index));
            if (hoverBld?.site === si && hoverBld.index === index) {
              ctx.beginPath();
              ctx.arc(bx, by, 18, 0, TURN);
              ctx.strokeStyle = rgba(COLOR.ink, 0.75);
              ctx.lineWidth = 1.5;
              ctx.stroke();
            }
            if (!symbol(buildingIcon(b.u), bx, by, buildingSize, isEnemy, down)) {
              ctx.fillStyle = down ? rgba(COLOR.panel, 0.8) : sideColor(isEnemy);
              ctx.fillRect(bx - 7, by - 7, 14, 14);
            }
            if (down) cross(bx, by, buildingSize * 0.3);
          });
          // every vehicle of the site at its mission position
          site.units.forEach((u, slot) => {
            // a ship is a site of one unit: its site symbol is drawn below, once
            if (!((u.e >> bit) & 1) || site.cat === "ship") return;
            const [ux, uy] = spotOf(`u:${si}:${slot}`, u.p);
            leader(lx(u.p[0]), ly(u.p[1]), ux, uy);
            hits.push({ on: On.Vehicle, x: ux, y: uy, reach: 13, site: si, index: slot });
            const known = state.units.get(slot);
            const dead = known?.[0] === "destroyed";
            const isHover = hoverUnit?.site === si && hoverUnit.slot === slot;
            const isPicked = selected.value === si && !hasOwnSymbol(site, state.total);
            if (isHover || isPicked) {
              ctx.beginPath();
              ctx.arc(ux, uy, 15, 0, TURN);
              ctx.strokeStyle = isPicked ? COLOR.amber : rgba(COLOR.ink, 0.75);
              ctx.lineWidth = isPicked ? 2.25 : 1.5;
              ctx.stroke();
            }
            if (!symbol(c.units[u.u]?.it ?? "tank", ux, uy, unitSize, isEnemy, dead)) {
              ctx.beginPath();
              ctx.arc(ux, uy, 3.5, 0, TURN);
              ctx.fillStyle = dead ? rgba(COLOR.panel, 0.8) : sideColor(isEnemy);
              ctx.fill();
              ctx.strokeStyle = dead ? rgba(COLOR.dim, 0.9) : known?.[2] ? COLOR.ink : rgba(COLOR.panel, 0.9);
              ctx.lineWidth = 1.25;
              ctx.stroke();
            }
            if (dead) {
              cross(ux, uy, unitSize * 0.28);
            } else if (known?.[2] && style !== "simple" && cam.ppm > FINE_PPM) {
              // on the game's map right now: a small dot under the symbol
              ctx.beginPath();
              ctx.arc(ux, uy + unitSize * 0.6, 2, 0, TURN);
              ctx.fillStyle = COLOR.ink;
              ctx.fill();
            }
            if (!dead && inFocus(si) && suspects.get(si)?.has(slot)) maybeMark(ux + 10, uy - 10);
          });
        }
        if (!detail || hasOwnSymbol(site, state.total)) {
          const [px, cy] = detail && site.cat !== "ship" ? spotOf(`s:${si}`, state.p) : [lx(state.p[0]), ly(state.p[1])];
          hits.push({ on: detail && site.cat === "ship" ? On.Vehicle : On.Site, x: px, y: cy, reach: detail && site.cat === "ship" ? 16 : 18, site: si, index: Math.max(0, site.units.findIndex((u) => (u.e >> bit) & 1)) });
          const marks = {
            enemy: isEnemy, cat: site.cat, size,
            strength: snap ? state.alive / Math.max(1, state.total) : null,
            total: state.total, destroyed: out,
            selected: selected.value === si, hovered: hovered.value === si || (site.cat === "ship" && hoverUnit?.site === si), seen: state.visible > 0,
          };
          if (state.ship && !state.ship.destroyed && state.ship.state !== "observed") {
            // a ship's estimated position: a dashed circle around the symbol
            ctx.beginPath();
            ctx.arc(px, cy, 19, 0, TURN);
            ctx.strokeStyle = rgba(sideColor(isEnemy), 0.75);
            ctx.lineWidth = 1.5;
            ctx.setLineDash([4, 4]);
            ctx.stroke();
            ctx.setLineDash([]);
          }
          if (!out && inFocus(si) && suspects.has(si)) maybeMark(px + 14, cy - 14);
          if (site.cat === "airfield" && style !== "simple" && site.rw?.length) {
            const longest = site.rw.reduce((a, b) => (Math.hypot(b[2] - b[0], b[3] - b[1]) > Math.hypot(a[2] - a[0], a[3] - a[1]) ? b : a));
            drawRunwayMark(ctx, px, cy, Math.atan2(-(longest[3] - longest[1]), longest[2] - longest[0]), isEnemy, out);
            drawSiteMarks(ctx, px, cy, 13, marks);
          } else if (style !== "simple" && site.cat === "ship" && symbol(c.units[site.units.find((u) => (u.e >> bit) & 1)?.u ?? ""]?.it ?? "destroyer", px, cy, 26, isEnemy, out)) {
            drawSiteMarks(ctx, px, cy, 12, marks);
          } else if (style !== "simple" && SITE_ICON[site.cat] && symbol(SITE_ICON[site.cat], px, cy, detail ? siteSize : minor ? 20 : 28, isEnemy, out)) {
            drawSiteMarks(ctx, px, cy, minor ? 9 : 13, marks);
          } else {
            drawSite(ctx, px, cy, marks);
          }
          const group = merged.get(si);
          if (group && group.length > 1) {
            // more sites under this symbol: zoom in (or click) to split them
            const text = `+${group.length - 1}`, lit = clusterHover?.includes(si);
            ctx.font = `700 10px ${FONT}`;
            const wide = ctx.measureText(text).width + 8;
            ctx.beginPath();
            ctx.roundRect(px + 6, cy + 5, wide, 14, 7);
            ctx.fillStyle = lit ? COLOR.ink : rgba(COLOR.panel, 0.92);
            ctx.fill();
            ctx.strokeStyle = rgba(COLOR.ink, 0.6);
            ctx.lineWidth = 1;
            ctx.stroke();
            ctx.fillStyle = lit ? COLOR.panel : COLOR.ink;
            ctx.textAlign = "left";
            ctx.textBaseline = "middle";
            ctx.fillText(text, px + 10, cy + 12.5);
          }
        }
        // What there is to say about the site: under its symbol, or above it where its vehicles are below.
        const lines: [string, string][] = [];
        if ((layers.labels || si === selected.value) && cam.ppm > 0.012 && !minor) {
          const status = state.destroyed ? (site.cat === "ship" ? " · sunk" : " · destroyed") : state.disarmed ? " · weapons destroyed" : "";
          lines.push([`${siteName(site)}${status}`, out ? rgba(COLOR.hostile, 0.95) : rgba(COLOR.ink, 0.9)]);
        }
        if (inFocus(si)) {
          // taken from its original owner during the battle
          if (state.captured) lines.push([isEnemy ? "taken by enemy" : "taken by you", isEnemy ? COLOR.hostile : COLOR.friendly]);
          // a destroyed unit here comes back on a timer
          const back = state.repairIn !== null && state.repairIn > 0 ? state.repairIn : soonest;
          if (back !== null) lines.push([`${state.repairIn ? "repaired" : "back"} in ${Math.floor(back / 60)}:${String(Math.round(back % 60)).padStart(2, "0")}`, COLOR.amber]);
        }
        if (lines.length) {
          const above = detail && site.cat !== "ship";
          const [tx, ty] = above ? spotOf(hasOwnSymbol(site, state.total) ? `s:${si}` : `u:${si}:${site.units.findIndex((u) => (u.e >> bit) & 1)}`, state.p) : [px, py];
          lines.forEach(([text, color], i) => label(ctx, text, tx, above ? ty - siteSize / 2 - 4 - (lines.length - i) * 13 : ty + (style !== "simple" ? 16 : size + 4) + i * 14, color, 11));
        }
      }
      if (!snap) return;

      // --- live contacts
      let aimNumber = 0;
      for (const contact of snap.contacts) {
        const px = lx(contact.p[0]), py = ly(contact.p[1]);
        if (contact.kind === "aim" || contact.kind === "poi") {
          // The player's own marks. Aiming points look like the point of interest,
          // in the game's yellow and numbered in the order the game lists them.
          const aim = contact.kind === "aim", near = aim ? null : guide.value;
          const tint = aim ? COLOR.aim : near?.on ? COLOR.hit : COLOR.poi;
          if (aim) aimNumber += 1;
          if (near) {
            // from the point to the target it is closest to
            const tx = lx(near.p[0]), ty = ly(near.p[1]), gap = Math.hypot(tx - px, ty - py);
            if (gap > 34) {
              ctx.beginPath();
              ctx.moveTo(px + ((tx - px) / gap) * 28, py + ((ty - py) / gap) * 28);
              ctx.lineTo(tx, ty);
              ctx.strokeStyle = tint;
              ctx.lineWidth = 2;
              ctx.stroke();
              ctx.beginPath();
              ctx.arc(tx, ty, 4, 0, TURN);
              ctx.fillStyle = tint;
              ctx.fill();
            }
          }
          if (!aim && snap.player) {
            ctx.beginPath();
            ctx.moveTo(lx(snap.player.p[0]), ly(snap.player.p[1]));
            ctx.lineTo(px, py);
            ctx.strokeStyle = rgba(tint, 0.55);
            ctx.lineWidth = 1.25;
            ctx.setLineDash([3, 5]);
            ctx.stroke();
            ctx.setLineDash([]);
          }
          if (!onScreen(px, py)) continue;
          const rings: [number, number, number][] = [[19, 5, 0.28], [19, 2.25, 1]];
          if (!aim) rings.push([8, 2, 1]);
          for (const [radius, line, alpha] of rings) {
            ctx.beginPath();
            ctx.arc(px, py, radius, 0, TURN);
            ctx.strokeStyle = rgba(tint, alpha);
            ctx.lineWidth = line;
            ctx.stroke();
          }
          ctx.beginPath();
          for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
            ctx.moveTo(px + dx * (aim ? 15 : 12), py + dy * (aim ? 15 : 12));
            ctx.lineTo(px + dx * 27, py + dy * 27);
          }
          ctx.strokeStyle = tint;
          ctx.lineWidth = 2.25;
          ctx.stroke();
          if (aim) {
            // the number rides on the ring, so the target under it stays visible
            ctx.beginPath();
            ctx.arc(px + 15, py - 15, 8.5, 0, TURN);
            ctx.fillStyle = tint;
            ctx.fill();
            ctx.strokeStyle = rgba(COLOR.panel, 0.9);
            ctx.lineWidth = 1.5;
            ctx.stroke();
            ctx.font = `700 11px ${FONT}`;
            ctx.textAlign = "center";
            ctx.textBaseline = "middle";
            ctx.fillStyle = "#1c1c1e";
            ctx.fillText(String(aimNumber), px + 15, py - 14.5);
          }
          // close up, text would cover the vehicles under the mark; the chip at the top says how far to move it
          if (detail) continue;
          if (snap.player) label(ctx, `${(Math.hypot(contact.p[0] - snap.player.p[0], contact.p[1] - snap.player.p[1]) / 1000).toFixed(1)} km`, px, py + 31, tint, 12);
          continue;
        }
        if (contact.kind === "air" && !layers.aircraft) continue;
        if (contact.kind === "ground" && !showConvoys) continue;
        // the game's marks for depots and strongpoints: this map has better symbols for them
        if (contact.kind === "zone" && !snap.unknown_map) continue;
        if (contact.aff !== "enemy" && enemyOnly) continue;
        if (!onScreen(px, py)) continue;
        const color = contact.aff === "enemy" ? COLOR.hostile : contact.aff === "ally" ? COLOR.friendly : COLOR.unknown;
        if (contact.kind === "air") {
          ctx.save();
          ctx.translate(px, py);
          ctx.rotate(Math.atan2(contact.dir[0], contact.dir[1]));
          ctx.beginPath();
          ctx.moveTo(0, -6);
          ctx.lineTo(4.5, 5);
          ctx.lineTo(0, 2.5);
          ctx.lineTo(-4.5, 5);
          ctx.closePath();
          ctx.fillStyle = color;
          ctx.fill();
          ctx.restore();
        } else if (contact.kind === "ground") {
          ctx.fillStyle = color;
          ctx.fillRect(px - 2.5, py - 2.5, 5, 5);
        } else {
          ctx.beginPath();
          ctx.arc(px, py, 5, 0, TURN);
          ctx.strokeStyle = color;
          ctx.lineWidth = 1.5;
          ctx.stroke();
        }
      }
      for (const convoy of showConvoys ? snap.convoys : []) {
        if (!convoy.enemy && enemyOnly) continue;
        const px = lx(convoy.p[0]), py = ly(convoy.p[1]);
        if (!onScreen(px, py)) continue;
        hits.push({ on: On.Column, x: px, y: py, reach: 14, site: -1, index: convoy.id });
        const isHover = convoy.id === hoveredConvoy.value;
        if (isHover) {
          ctx.beginPath();
          ctx.arc(px, py, 15, 0, TURN);
          ctx.strokeStyle = rgba(COLOR.ink, 0.75);
          ctx.lineWidth = 1.5;
          ctx.stroke();
        }
        drawChevron(ctx, px, py, Math.atan2(convoy.dir[0], convoy.dir[1]), 9, sideColor(convoy.enemy), convoy.state === "observed" ? "solid" : convoy.state === "predicted" ? "hollow" : "ghost");
        if (isHover) {
          const what = `${convoy.n} ${convoy.kind === "armor" ? "armoured vehicles" : convoy.kind === "supply" ? "supply trucks" : "vehicles"}`;
          const how = convoy.state === "observed" ? "" : convoy.state === "predicted" ? ` · estimated, unseen ${Math.round((convoy.unseen_s ?? 0) / 60)} min` : " · expected";
          label(ctx, `${convoy.enemy ? "Enemy" : "Friendly"} column · ${what}${how}`, px + 20, py - 14, convoy.state === "observed" ? COLOR.ink : COLOR.amber, 11, "left");
          const dest = convoy.to !== null ? v.sites[convoy.to] : null;
          if (dest) {
            const eta = convoy.eta_s !== null ? ` in ${Math.floor(convoy.eta_s / 60)}:${String(Math.round(convoy.eta_s % 60)).padStart(2, "0")}` : "";
            label(ctx, `to ${siteName(dest)}${eta}`, px + 20, py + 1, rgba(COLOR.ink, 0.8), 10.5, "left");
          }
        }
      }
      if (snap.player) {
        const p = snap.player, px = lx(p.p[0]), py = ly(p.p[1]);
        const angle = Math.atan2(p.dir[0], p.dir[1]);
        ctx.beginPath();
        ctx.moveTo(px, py);
        ctx.lineTo(px + Math.sin(angle) * 10000 * ppm, py - Math.cos(angle) * 10000 * ppm);
        ctx.strokeStyle = rgba(COLOR.ink, 0.5);
        ctx.lineWidth = 1;
        ctx.stroke();
        ctx.save();
        ctx.translate(px, py);
        ctx.rotate(angle);
        ctx.beginPath();
        ctx.moveTo(0, -9);
        ctx.lineTo(7, 7);
        ctx.lineTo(0, 3);
        ctx.lineTo(-7, 7);
        ctx.closePath();
        ctx.fillStyle = COLOR.ink;
        ctx.fill();
        ctx.strokeStyle = COLOR.panel;
        ctx.lineWidth = 1.5;
        ctx.stroke();
        ctx.restore();
        label(ctx, "You", px + 12, py - 6, COLOR.ink, 11.5, "left");
      }
    };

    const paint = (time: number) => {
      frame = 0;
      const more = glide(time);
      lastFrame = time;
      try {
        if (baseDirty) {
          baseDirty = false;
          paintBase();
        }
        if (liveDirty) {
          liveDirty = false;
          paintLive();
        }
      } catch (error) {
        reportProblem(`Map: ${(error as Error)?.stack ?? error}`); // the next change draws again
      }
      if (more) invalidate(true);
    };

    // -------------------------------------------------------- interaction
    /** What the pointer rests on, from what was drawn last. */
    const hitAt = (px: number, py: number): Hit | null => {
      const x = px / unit, y = py / unit;
      let best: Hit | null = null, bestD = 0;
      for (const hit of hits) {
        const d = Math.hypot(hit.x - x, hit.y - y);
        if (d >= hit.reach || (best && (hit.on > best.on || (hit.on === best.on && d >= bestD)))) continue;
        best = hit;
        bestD = d;
      }
      return best;
    };
    const groupOf = (hit: Hit | null) => (hit?.on === On.Site ? clusters.find((cl) => cl.si === hit.site && cl.members.length > 1) : undefined);

    const showHover = (hit: Hit | null, at: { x: number; y: number } | null) => {
      const building = hit?.on === On.Building ? { site: hit.site, index: hit.index } : null;
      const vehicle = hit?.on === On.Vehicle ? { site: hit.site, slot: hit.index } : null;
      const group = groupOf(hit)?.members ?? null;
      const site = hit?.on === On.Site && !group ? hit.site : null;
      const column = hit?.on === On.Column ? hit.index : null;
      if (column !== hoveredConvoy.value) hoveredConvoy.value = column;
      if (building?.site !== hoveredBuilding.value?.site || building?.index !== hoveredBuilding.value?.index) hoveredBuilding.value = building;
      if (vehicle?.site !== hoveredUnit.value?.site || vehicle?.slot !== hoveredUnit.value?.slot) hoveredUnit.value = vehicle;
      if (String(group) !== String(hoveredCluster.value)) hoveredCluster.value = group;
      if (site !== hovered.value) hovered.value = site;
      if (hit || hoverAt.value) hoverAt.value = hit ? at : null;
    };
    const clearHover = () => showHover(null, null);

    let drag: { x: number; y: number; moved: boolean } | null = null;
    const point = (e: MouseEvent): V2 => {
      const rect = host.getBoundingClientRect();
      return [e.clientX - rect.left, e.clientY - rect.top];
    };
    const down = (e: PointerEvent) => {
      if (e.button !== 0) return;
      const [px, py] = point(e);
      host.setPointerCapture(e.pointerId);
      drag = { x: px, y: py, moved: false };
    };
    const move = (e: PointerEvent) => {
      const [px, py] = point(e);
      onCursor?.(toWorld(px, py));
      if (!drag) {
        const hit = hitAt(px, py);
        showHover(hit, { x: e.clientX, y: e.clientY });
        host.style.cursor = hit ? "pointer" : "grab";
        return;
      }
      const dx = px - drag.x, dy = py - drag.y;
      if (!drag.moved && Math.abs(dx) + Math.abs(dy) <= 3) return;
      drag.moved = true;
      clearHover();
      if (prefs.value.follow) setPref({ follow: false }); // moving the map yourself ends "follow me"
      zooming = flight = null;
      cam.x -= dx / cam.ppm;
      cam.z += dy / cam.ppm;
      drag.x = px;
      drag.y = py;
      clamp();
      invalidate(true);
      saveSoon();
    };
    const up = (e: PointerEvent) => {
      if (drag && !drag.moved) {
        const hit = hitAt(...point(e));
        const group = groupOf(hit);
        if (group) {
          // a merged symbol: zoom in until its sites come apart
          const states = siteStates.value;
          const pts = group.members.map((si) => states.get(si)?.p ?? variant.value!.sites[si].p);
          focusOn([pts.reduce((a, p) => a + p[0], 0) / pts.length, pts.reduce((a, p) => a + p[1], 0) / pts.length], detailPpm() * 1.15);
        } else {
          selected.value = hit && hit.on !== On.Column ? hit.site : null;
        }
      }
      drag = null;
    };
    /** Double click: straight to the vehicles at this spot. */
    const twice = (e: MouseEvent) => {
      const [x, z] = toWorld(...point(e));
      flyTo(x, z, Math.max(cam.ppm * 2, detailPpm() * 2));
    };
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const [px, py] = point(e);
      const turned = e.deltaMode === 1 ? e.deltaY * 33 : e.deltaMode === 2 ? e.deltaY * 100 : e.deltaY;
      // a mouse wheel clicks in big steps; a touchpad glides in small ones, smaller still when pinching
      const speed = e.ctrlKey && Math.abs(turned) < 50 ? 0.012 : Math.abs(turned) >= 50 ? 0.0034 : 0.003;
      const step = Math.exp(-Math.max(-250, Math.min(250, turned)) * speed);
      flight = null;
      zooming = { ppm: clampZoom((zooming?.ppm ?? cam.ppm) * step), px, py };
      invalidate(true);
    };
    const leave = () => {
      onCursor?.(null);
      clearHover();
    };
    const noMenu = (e: Event) => e.preventDefault();

    host.addEventListener("pointerdown", down);
    host.addEventListener("pointermove", move);
    host.addEventListener("pointerup", up);
    host.addEventListener("pointerleave", leave);
    host.addEventListener("dblclick", twice);
    host.addEventListener("wheel", wheel, { passive: false });
    host.addEventListener("contextmenu", noMenu);
    const observer = new ResizeObserver(resize);
    observer.observe(host);
    resize();
    loadIcons();

    const stops = [
      effect(() => {
        // another map or side layout: where to look, its roads and its picture
        const l = level.value, layoutId = viewVariant.value;
        variant.value;
        if (!l) return;
        if (fitted !== `${l.id}:${layoutId}`) {
          fitted = `${l.id}:${layoutId}`;
          zooming = flight = null;
          if (!restoreCamera(l)) fit(l);
          clamp();
        }
        if (l.lines && roads?.id !== l.id && loadingRoads !== l.id) {
          loadingRoads = l.id;
          packJson<RoadLines>(`levels/${l.lines}`)
            .then((data) => {
              if (level.value?.id !== l.id) return;
              roads = { id: l.id, shown: data.shown.map((kind) => ({ c: kind.c, w: kind.w, lines: kind.l.map(boxed) })), extra: data.extra.map(boxed) };
              invalidate(true);
            })
            .catch(() => (loadingRoads = ""));
        }
        const wanted = `${l.id}:${pictureSource(l)}`;
        again.value;
        const lost = graphicsLost.value !== losses;
        losses = graphicsLost.value;
        if (loadingPicture !== wanted || lost) {
          loadingPicture = wanted;
          if (picture?.id !== l.id) {
            picture = null;
            pictureRef.current!.replaceChildren();
          }
          const attempt = losses;
          if (isWeb && !picture && l.image_small) {
            // over the internet the big picture takes a while: the small one is there at once
            loadPicture({ ...l, image: l.image_small }).then((quick) => {
              if (!quick || picture || loadingPicture !== wanted) return;
              picture = quick;
              pictureRef.current!.replaceChildren(...quick.copies);
              invalidate(true);
            }).catch(() => {});
          }
          loadPicture(l, picture)
            .then((loaded) => {
              if (!loaded || loadingPicture !== wanted || losses !== attempt) return;
              picture = loaded;
              pictureRef.current!.replaceChildren(...loaded.copies);
              invalidate(true);
            })
            .catch((error) => {
              if (loadingPicture !== wanted) return;
              loadingPicture = "";
              reportProblem(`The map picture could not be loaded: ${error}`);
              setTimeout(() => (again.value = again.peek() + 1), 3000);
            });
        }
        invalidate(true);
      }),
      effect(() => {
        prefs.value;
        invalidate(true);
      }),
      effect(() => {
        snapshot.value; siteStates.value; selected.value; hovered.value; eraIndex.value; enemyTeam.value;
        iconVersion.value; hoveredUnit.value; hoveredBuilding.value; hoveredCluster.value; hoveredConvoy.value;
        invalidate();
      }),
      effect(() => {
        coverVersion.value;
        const canvas = coverCanvas(), box = coverRef.current!;
        if (canvas && canvas.parentElement !== box) box.replaceChildren(canvas);
        box.hidden = !prefs.value.layers.cover || terrainReady.value !== level.value?.id;
        invalidate(true);
      }),
      effect(() => {
        // "Follow me": keep the player in the middle of the map.
        const s = snapshot.value;
        if (!prefs.value.follow || !isLive.value || !s?.player) return;
        flight = null;
        cam.x = s.player.p[0];
        cam.z = s.player.p[1];
        clamp();
        invalidate(true);
      }),
      effect(() => {
        // Recompute terrain cover when the sites, their state or the altitude change.
        const l = level.value, v = variant.value, c = core.value, p = prefs.value;
        if (graphicsLost.value !== coverLosses) {
          coverLosses = graphicsLost.value;
          forgetCover();
        }
        if (!p.layers.cover) {
          clearCover();
          return;
        }
        if (!l || !v || !c || !l.terrain) return;
        if (terrainReady.value !== l.id) {
          loadTerrain(l).catch(() => {});
          return;
        }
        const bit = eraIndex.value, enemy = enemyTeam.value, states = siteStates.value;
        const sites: { x: number; z: number; reach: number }[] = [];
        v.sites.forEach((site, si) => {
          const state = states.get(si);
          if ((state?.owner ?? site.team) !== enemy || (site.moves && site.cat !== "ship") || state?.ship?.destroyed) return;
          let far = 0;
          site.units.forEach((u, slot) => {
            if (((u.e >> bit) & 1) && state?.units.get(slot)?.[0] !== "destroyed") far = Math.max(far, reachOf(u.u), u.tr ?? 0);
          });
          const here = state?.p ?? site.p;
          if (far > 0) sites.push({ x: here[0], z: here[1], reach: far });
        });
        const liveAlt = isLive.value ? snapshot.value?.player?.alt_m : null;
        const follow = p.coverLive && liveAlt != null;
        requestCover(l, sites, follow ? liveAlt! : p.coverAlt, follow ? false : p.coverAgl);
      }),
      effect(() => {
        const request = focusRequest.value;
        if (!request) return;
        if (prefs.peek().follow) setPref({ follow: false }); // looking somewhere else ends "follow me"
        flyTo(request.p[0], request.p[1], Math.max(cam.ppm, request.zoom ?? 0));
      }),
    ];
    return () => {
      stops.forEach((stop) => stop());
      observer.disconnect();
      host.removeEventListener("pointerdown", down);
      host.removeEventListener("pointermove", move);
      host.removeEventListener("pointerup", up);
      host.removeEventListener("pointerleave", leave);
      host.removeEventListener("dblclick", twice);
      host.removeEventListener("wheel", wheel);
      host.removeEventListener("contextmenu", noMenu);
      if (frame) cancelAnimationFrame(frame);
    };
  }, []);

  const light = prefs.value.mapLight, gamma = gammaOf(light).toFixed(3);
  return (
    <div class="map" ref={wrap}>
      <svg width="0" height="0" style="position:absolute" aria-hidden="true">
        <filter id="ntl-map-tone" color-interpolation-filters="sRGB">
          <feComponentTransfer>
            <feFuncR type="gamma" amplitude="1" exponent={gamma} offset="0" />
            <feFuncG type="gamma" amplitude="1" exponent={gamma} offset="0" />
            <feFuncB type="gamma" amplitude="1" exponent={gamma} offset="0" />
          </feComponentTransfer>
        </filter>
      </svg>
      <div class="map-ground" style={{ filter: toneOf(light) }}>
        <div class="map-picture" ref={pictureRef} />
        <canvas ref={baseRef} />
      </div>
      <div class="map-cover" ref={coverRef} />
      <div class="map-glows" ref={glowRef} />
      <canvas ref={liveRef} />
    </div>
  );
}
