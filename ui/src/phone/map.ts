// The map on a phone. The picture is one image that the graphics chip moves; on
// top of it lies one canvas with everything else. What has to be drawn is
// prepared once whenever something in the battle changes, so that a frame while
// the map is dragged is nothing but a loop over ready-made symbols.

import { effect, signal } from "@preact/signals";
import { core, crowds, enemyTeam, eraIndex, focusRequest, guide, isLive, level, prefs, selected, siteName, siteShown, siteStates, snapshot, convoysShown, variant } from "../store";
import { packUrl } from "../transport";
import { iconBitmap, iconVersion, loadIcons, SITE_ICON } from "../map/icons";
import { outline, type Arc, type Circle } from "../map/reach";
import { COLOR, drawChevron, drawRunwayMark, drawSite, drawSiteMarks, FONT, isMinor, label, rgba, sideColor } from "../map/symbols";
import type { Level } from "../types";
import { seenSites } from "./live";

/** Keep the map on the player's aircraft. Dragging the map ends it. */
export const following = signal(true);
/** How much of the lower edge the panel covers. */
export const coveredBelow = signal(0);

const TURN = Math.PI * 2;
/** From here on (pixels per metre) every vehicle is a dot of its own. */
const VEHICLES = 0.02;
const MOST = 0.35;
/** Symbols closer together than this would hide each other: the less important one becomes a dot. */
const ROOM = 25;
const SYMBOL = 26;
const RANK: Record<string, number> = { long_sam: 0, airfield: 1, short_sam: 2, ship: 3, fuel_factory: 4, ammo_factory: 4, assembly_area: 5, strongpoint: 6, tbm: 7, coastal: 7, mlrs: 8, ew_radar: 9 };

interface Item {
  si: number; x: number; z: number; cat: string; enemy: boolean; out: boolean; minor: boolean; hit: number | null; total: number;
  icon: string | null; runway: number | null; estimated: boolean; dot: boolean;
  /** Its vehicles: x, z, destroyed. */
  units: [number, number, boolean][];
}

export function startMap(host: HTMLElement): () => void {
  const picture = host.appendChild(document.createElement("div"));
  picture.className = "picture";
  const canvas = host.appendChild(document.createElement("canvas"));
  const ctx = canvas.getContext("2d")!;
  const cam = { x: 0, z: 0, ppm: 0.004 };
  let width = 1, height = 1, dpr = 1, frame = 0, fitted = "";
  let items: Item[] = [], placedAt = 0;
  let circles: Circle[] = [], arcs: Arc[][] = [], circleKey = "";

  const sx = (x: number) => (x - cam.x) * cam.ppm + width / 2;
  const sy = (z: number) => (cam.z - z) * cam.ppm + height / 2;
  const redraw = () => {
    if (!frame) frame = requestAnimationFrame(draw);
  };

  // ------------------------------------------------------------- the picture
  let shown = "", sharp = false;
  /** The small copy is enough for most of the time; the big one is only fetched close up. */
  const usePicture = async (l: Level, big: boolean) => {
    const file = big ? l.image : l.image_small ?? l.image;
    if (!file || shown === file) return;
    const wanted = (shown = file);
    const image = new Image();
    image.src = packUrl(`levels/${file}`);
    try {
      await image.decode();
    } catch {
      // lost on the way: once more in a moment, the other one in case this one does not exist
      if (shown === wanted) shown = "";
      setTimeout(() => !shown && level.peek() === l && usePicture(l, !big), 2500);
      return;
    }
    if (shown !== wanted) return;
    picture.replaceChildren(image);
    redraw();
  };
  const placePicture = (l: Level) => {
    const image = picture.firstElementChild as HTMLImageElement | null;
    const [x0, z0, x1, z1] = l.bounds;
    if (!sharp && l.image_small && (x1 - x0) * cam.ppm * dpr > 2048 * 1.8) {
      sharp = true;
      usePicture(l, true);
    }
    if (image?.naturalWidth) image.style.transform = `translate3d(${sx(x0)}px, ${sy(z1)}px, 0) scale(${((x1 - x0) * cam.ppm) / image.naturalWidth}, ${((z1 - z0) * cam.ppm) / image.naturalHeight})`;
  };

  // ---------------------------------------------------------- what to draw
  const prepare = () => {
    const v = variant.value, c = core.value;
    items = [];
    if (!v || !c) return;
    const bit = eraIndex.value, enemy = enemyTeam.value, live = isLive.value, found: Circle[] = [];
    v.sites.forEach((site, si) => {
      const state = siteStates.value.get(si);
      if (!state || !siteShown(site, si) || (!state.total && !site.bld?.length && site.cat !== "airfield")) return;
      if (site.cat === "other" || site.cat === "radar_pad" || (site.moves && site.cat !== "ship")) return;
      const isEnemy = state.owner === enemy, out = state.destroyed || state.disarmed || !!state.ship?.destroyed;
      let reach = 0;
      const units: Item["units"] = [];
      site.units.forEach((u, slot) => {
        if (!((u.e >> bit) & 1)) return;
        const dead = state.units.get(slot)?.[0] === "destroyed", spec = c.units[u.u];
        if (!dead) reach = Math.max(reach, spec?.eng ?? spec?.ai_eng ?? spec?.gun ?? 0, u.tr ?? 0);
        if (site.cat !== "ship") units.push([u.p[0], u.p[1], dead]);
      });
      if (isEnemy && reach > 0 && !state.ship?.destroyed) found.push({ x: state.p[0], z: state.p[1], r: reach });
      const longest = site.cat === "airfield" && site.rw?.length ? site.rw.reduce((a, b) => (Math.hypot(b[2] - b[0], b[3] - b[1]) > Math.hypot(a[2] - a[0], a[3] - a[1]) ? b : a)) : null;
      const first = site.units.find((u) => (u.e >> bit) & 1);
      items.push({
        si, x: state.p[0], z: state.p[1], cat: site.cat, enemy: isEnemy, out, minor: isMinor(site.cat), units, dot: false,
        hit: live ? state.alive / Math.max(1, state.total) : null, total: state.total,
        icon: site.cat === "ship" ? c.units[first?.u ?? ""]?.it ?? "destroyer" : SITE_ICON[site.cat] ?? null,
        runway: longest && Math.atan2(-(longest[3] - longest[1]), longest[2] - longest[0]),
        estimated: !!state.ship && state.ship.state !== "observed",
      });
    });
    // enemies first, then by weight; what is gone gives way
    const rank = (i: Item) => (i.out ? 40 : 0) + (i.minor ? 20 : RANK[i.cat] ?? 12) + (i.enemy ? 0 : 6);
    items.sort((a, b) => rank(a) - rank(b));
    const key = found.map((o) => `${o.x},${o.z},${o.r}`).join(";");
    if (key !== circleKey) {
      circleKey = key;
      circles = found;
      arcs = outline(found);
    }
    placedAt = 0;
  };
  /** Decides which symbols have room at this zoom. Depends on the zoom only, so nothing flickers while dragging. */
  const place = () => {
    if (placedAt === cam.ppm) return;
    placedAt = cam.ppm;
    const cells = new Map<number, Item[]>(), close = cam.ppm > VEHICLES;
    for (const item of items) {
      const x = item.x * cam.ppm, y = item.z * cam.ppm, cx = Math.floor(x / ROOM), cy = Math.floor(y / ROOM);
      item.dot = item.minor && !close;
      for (let gx = cx - 1; gx <= cx + 1 && !item.dot; gx++) {
        for (let gy = cy - 1; gy <= cy + 1 && !item.dot; gy++) {
          item.dot = !!cells.get(gx * 100_003 + gy)?.some((o) => Math.hypot(o.x * cam.ppm - x, o.z * cam.ppm - y) < ROOM);
        }
      }
      if (item.dot) continue;
      const cell = cx * 100_003 + cy;
      (cells.get(cell) ?? cells.set(cell, []).get(cell)!).push(item);
    }
  };

  const dot = (x: number, y: number, r: number, color: string) => {
    ctx.beginPath();
    ctx.arc(x, y, r, 0, TURN);
    ctx.fillStyle = color;
    ctx.fill();
  };
  const drawItem = (item: Item, x: number, y: number) => {
    const chosen = item.si === selected.value;
    if (item.dot && !chosen) {
      dot(x, y, item.minor ? 3 : 4, item.out ? rgba(COLOR.dim, 0.8) : rgba(sideColor(item.enemy), 0.95));
      return;
    }
    const marks = { enemy: item.enemy, cat: item.cat, size: 10, strength: item.hit, total: item.total, destroyed: item.out, selected: chosen, hovered: false, seen: seenSites.value.has(item.si) };
    if (item.estimated && !item.out) {
      ctx.beginPath();
      ctx.arc(x, y, 18, 0, TURN);
      ctx.strokeStyle = rgba(sideColor(item.enemy), 0.7);
      ctx.lineWidth = 1.5;
      ctx.setLineDash([4, 4]);
      ctx.stroke();
      ctx.setLineDash([]);
    }
    const style = prefs.value.iconStyle === "simple" ? "nato" : prefs.value.iconStyle;
    const bitmap = item.icon && iconBitmap(style, item.icon, item.enemy, item.out, item.minor ? 20 : SYMBOL, dpr);
    if (item.runway !== null) drawRunwayMark(ctx, x, y, item.runway, item.enemy, item.out);
    else if (bitmap) ctx.drawImage(bitmap, x - bitmap.width / dpr / 2, y - bitmap.height / dpr / 2, bitmap.width / dpr, bitmap.height / dpr);
    else return drawSite(ctx, x, y, marks);
    drawSiteMarks(ctx, x, y, item.minor ? 9 : 12, marks);
  };

  function draw() {
    frame = 0;
    const l = level.value, v = variant.value;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, width, height);
    if (!l || !v) return;
    if (fitted !== l.id) fit(l);
    const s = isLive.value ? snapshot.value : null;
    if (following.value && s?.player && !fingers.size) {
      cam.x = s.player.p[0];
      cam.z = s.player.p[1] - coveredBelow.value / 2 / cam.ppm;
    }
    clamp(l);
    placePicture(l);
    place();
    const inView = (x: number, y: number, by = 30) => x > -by && y > -by && x < width + by && y < height + by;

    // where the enemy's air defence reaches
    if (circles.length) {
      const near = (o: Circle) => inView(sx(o.x), sy(o.z), o.r * cam.ppm);
      ctx.beginPath();
      for (const o of circles) {
        if (!near(o)) continue;
        ctx.moveTo(sx(o.x) + o.r * cam.ppm, sy(o.z));
        ctx.arc(sx(o.x), sy(o.z), o.r * cam.ppm, 0, TURN);
      }
      ctx.fillStyle = rgba(COLOR.hostile, 0.08);
      ctx.fill();
      ctx.beginPath();
      circles.forEach((o, i) => {
        if (!near(o)) return;
        const x = sx(o.x), y = sy(o.z), r = o.r * cam.ppm;
        for (const [from, to] of arcs[i]) {
          ctx.moveTo(x + Math.cos(from) * r, y - Math.sin(from) * r);
          ctx.arc(x, y, r, -from, -to, true);
        }
      });
      ctx.strokeStyle = rgba(COLOR.hostile, 0.7);
      ctx.lineWidth = 1.5;
      ctx.stroke();
    }

    // vehicles as dots once there is room for them
    if (cam.ppm > VEHICLES) {
      const r = cam.ppm > 0.08 ? 4.5 : 3;
      for (const item of items) {
        if (!item.units.length || !inView(sx(item.x), sy(item.z), 2500 * cam.ppm)) continue;
        const alive = sideColor(item.enemy);
        for (const [ux, uz, dead] of item.units) {
          const x = sx(ux), y = sy(uz);
          if (!inView(x, y, 6)) continue;
          dot(x, y, r + 1, "rgba(16,16,18,0.85)");
          dot(x, y, r, dead ? COLOR.dim : alive);
          if (!dead) continue;
          ctx.beginPath();
          ctx.moveTo(x - r, y - r);
          ctx.lineTo(x + r, y + r);
          ctx.moveTo(x + r, y - r);
          ctx.lineTo(x - r, y + r);
          ctx.strokeStyle = COLOR.hostile;
          ctx.lineWidth = 1.5;
          ctx.stroke();
        }
      }
    }

    // sites; the most important ones on top
    ctx.lineCap = "round";
    for (let i = items.length - 1; i >= 0; i--) {
      const item = items[i], x = sx(item.x), y = sy(item.z);
      // close up, a guard post's own vehicle says it all
      if (inView(x, y) && !(item.minor && cam.ppm > VEHICLES)) drawItem(item, x, y - (cam.ppm > VEHICLES && item.units.length > 1 ? 22 : 0));
    }
    ctx.lineCap = "butt";
    if (!s) return;

    // many enemies in one place
    const said: [number, number][] = [];
    for (const crowd of crowds.value) {
      const x = sx(crowd.p[0]), y = sy(crowd.p[1]), r = Math.max(20, crowd.r * cam.ppm);
      if (!inView(x, y, r)) continue;
      ctx.beginPath();
      ctx.arc(x, y, r, 0, TURN);
      ctx.fillStyle = rgba(COLOR.amber, 0.25);
      ctx.fill();
      ctx.strokeStyle = COLOR.amber;
      ctx.lineWidth = 2;
      ctx.stroke();
      if (said.some(([sx, sy]) => Math.hypot(sx - x, sy - y) < 64)) continue; // no room for another text
      said.push([x, y]);
      label(ctx, `${crowd.count} enemies`, x, y + r + 3, COLOR.amber, 12);
    }
    for (const c of s.contacts) {
      const x = sx(c.p[0]), y = sy(c.p[1]);
      if (c.kind === "ground") {
        if (!inView(x, y)) continue;
        ctx.fillStyle = c.aff === "enemy" ? COLOR.hostile : c.aff === "ally" ? COLOR.friendly : COLOR.unknown;
        ctx.fillRect(x - 2, y - 2, 4, 4);
      } else if (c.kind === "air" && inView(x, y)) {
        drawChevron(ctx, x, y, Math.atan2(c.dir[0], c.dir[1]), 6.5, c.aff === "enemy" ? COLOR.hostile : c.aff === "ally" ? COLOR.friendly : COLOR.unknown, "solid");
      }
    }
    if (convoysShown.value) {
      for (const convoy of s.convoys) {
        const x = sx(convoy.p[0]), y = sy(convoy.p[1]);
        if (!inView(x, y) || (prefs.value.enemyOnly && !convoy.enemy)) continue;
        drawChevron(ctx, x, y, Math.atan2(convoy.dir[0], convoy.dir[1]), 9, sideColor(convoy.enemy), convoy.state === "observed" ? "solid" : convoy.state === "predicted" ? "hollow" : "ghost");
        if (convoy.enemy && cam.ppm > 0.008) label(ctx, String(convoy.n), x, y + 9, COLOR.ink, 11);
      }
    }
    // the player's own marks
    let number = 0;
    const g = guide.value;
    for (const c of s.contacts) {
      if (c.kind !== "aim" && c.kind !== "poi") continue;
      const x = sx(c.p[0]), y = sy(c.p[1]), aim = c.kind === "aim", tint = aim ? COLOR.aim : g?.on ? COLOR.hit : COLOR.poi;
      if (aim) number += 1;
      if (!aim && g) {
        ctx.beginPath();
        ctx.moveTo(x, y);
        ctx.lineTo(sx(g.p[0]), sy(g.p[1]));
        ctx.strokeStyle = tint;
        ctx.lineWidth = 2;
        ctx.stroke();
        dot(sx(g.p[0]), sy(g.p[1]), 4, tint);
      }
      if (!inView(x, y)) continue;
      ctx.beginPath();
      ctx.arc(x, y, 14, 0, TURN);
      for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
        ctx.moveTo(x + dx * 9, y + dy * 9);
        ctx.lineTo(x + dx * 21, y + dy * 21);
      }
      ctx.strokeStyle = tint;
      ctx.lineWidth = 2.25;
      ctx.stroke();
      if (aim) label(ctx, String(number), x + 14, y - 22, tint, 12);
    }
    if (s.player) {
      const x = sx(s.player.p[0]), y = sy(s.player.p[1]);
      dot(x, y, 17, rgba(COLOR.unknown, 0.18));
      drawChevron(ctx, x, y, Math.atan2(s.player.dir[0], s.player.dir[1]), 13, COLOR.unknown, "solid");
    }
    const chosen = selected.value !== null ? items.find((i) => i.si === selected.value) : null;
    if (chosen) {
      ctx.font = `600 13px ${FONT}`;
      label(ctx, siteName(v.sites[chosen.si]), sx(chosen.x), sy(chosen.z) + 20, COLOR.ink, 13);
    }
  }

  // ----------------------------------------------------------------- camera
  const span = (l: Level) => Math.max(l.bounds[2] - l.bounds[0], l.bounds[3] - l.bounds[1]);
  const clamp = (l: Level) => {
    cam.ppm = Math.min(MOST, Math.max((Math.min(width, height) / span(l)) * 0.9, cam.ppm));
    cam.x = Math.min(l.bounds[2], Math.max(l.bounds[0], cam.x));
    cam.z = Math.min(l.bounds[3], Math.max(l.bounds[1], cam.z));
  };
  const fit = (l: Level) => {
    fitted = l.id;
    const sites = variant.value?.sites ?? [], xs = sites.map((s) => s.p[0]), zs = sites.map((s) => s.p[1]);
    if (!xs.length) return;
    const [a, b, c, d] = [Math.min(...xs), Math.max(...xs), Math.min(...zs), Math.max(...zs)], below = coveredBelow.value;
    cam.ppm = Math.min(width / (b - a + 6000), (height - below - 60) / (d - c + 6000));
    cam.x = (a + b) / 2;
    cam.z = (c + d) / 2 - (below - 60) / 2 / cam.ppm;
    if (following.value && snapshot.value?.player) cam.ppm *= 1.7; // around the aircraft, closer in
  };
  const zoomAt = (px: number, py: number, factor: number) => {
    const l = level.value;
    if (!l) return;
    const x = (px - width / 2) / cam.ppm + cam.x, z = cam.z - (py - height / 2) / cam.ppm;
    cam.ppm *= factor;
    clamp(l);
    cam.x = x - (px - width / 2) / cam.ppm;
    cam.z = z + (py - height / 2) / cam.ppm;
    redraw();
  };

  // ---------------------------------------------------------------- fingers
  const fingers = new Map<number, { x: number; y: number }>();
  let moved = 0, downAt = 0, tapAt = 0, tap = { x: 0, y: 0 }, speed = { x: 0, y: 0, at: 0 }, gliding = 0;
  const at = (e: PointerEvent) => {
    const box = host.getBoundingClientRect();
    return { x: e.clientX - box.left, y: e.clientY - box.top };
  };
  const down = (e: PointerEvent) => {
    host.setPointerCapture(e.pointerId);
    cancelAnimationFrame(gliding);
    if (!fingers.size) [moved, downAt] = [0, e.timeStamp];
    else moved = 99; // two fingers are never a tap
    fingers.set(e.pointerId, at(e));
    speed = { x: 0, y: 0, at: e.timeStamp };
  };
  const move = (e: PointerEvent) => {
    const before = fingers.get(e.pointerId);
    if (!before) return;
    const point = at(e), dx = point.x - before.x, dy = point.y - before.y;
    if (fingers.size === 1) {
      moved += Math.hypot(dx, dy);
      if (moved < 7) return; // a finger is never quite still
      following.value = false;
      cam.x -= dx / cam.ppm;
      cam.z += dy / cam.ppm;
      const ms = Math.max(1, e.timeStamp - speed.at);
      speed = { x: speed.x * 0.6 + (dx / ms) * 0.4, y: speed.y * 0.6 + (dy / ms) * 0.4, at: e.timeStamp };
      redraw();
    } else {
      const other = [...fingers].find(([id]) => id !== e.pointerId)?.[1];
      if (other) {
        const was = Math.hypot(before.x - other.x, before.y - other.y), is = Math.hypot(point.x - other.x, point.y - other.y);
        if (!following.peek()) {
          cam.x -= dx / 2 / cam.ppm;
          cam.z += dy / 2 / cam.ppm;
        }
        if (was > 10) zoomAt((point.x + other.x) / 2, (point.y + other.y) / 2, is / was);
      }
    }
    fingers.set(e.pointerId, point);
  };
  const up = (e: PointerEvent) => {
    if (!fingers.delete(e.pointerId) || fingers.size) return;
    if (moved < 7 && e.timeStamp - downAt < 500 && e.type === "pointerup") {
      const point = at(e);
      if (e.timeStamp - tapAt < 320 && Math.hypot(point.x - tap.x, point.y - tap.y) < 30) {
        zoomAt(point.x, point.y, 2);
        tapAt = 0;
        return;
      }
      [tapAt, tap] = [e.timeStamp, point];
      pick(point.x, point.y);
      return;
    }
    // let go while moving: the map glides on for a moment
    let { x, y } = e.timeStamp - speed.at < 60 ? speed : { x: 0, y: 0 }, last = performance.now();
    const glide = (time: number) => {
      const ms = Math.min(40, time - last);
      last = time;
      cam.x -= (x * ms) / cam.ppm;
      cam.z += (y * ms) / cam.ppm;
      x *= Math.exp(-ms / 220);
      y *= Math.exp(-ms / 220);
      redraw();
      if (Math.hypot(x, y) > 0.02) gliding = requestAnimationFrame(glide);
    };
    if (Math.hypot(x, y) > 0.15) gliding = requestAnimationFrame(glide);
    redraw();
  };
  const pick = (px: number, py: number) => {
    let best: number | null = null, near = 30;
    for (const item of items) {
      const lifted = cam.ppm > VEHICLES && item.units.length > 1 && !item.minor ? 22 : 0;
      // a small dot has to be hit better than a symbol
      const d = Math.hypot(sx(item.x) - px, sy(item.z) - lifted - py) + (item.dot ? 8 : 0);
      if (d < near) [best, near] = [item.si, d];
    }
    selected.value = best;
  };
  const wheel = (e: WheelEvent) => {
    e.preventDefault();
    const box = host.getBoundingClientRect();
    zoomAt(e.clientX - box.left, e.clientY - box.top, Math.exp(-e.deltaY * 0.0016));
  };
  host.addEventListener("pointerdown", down);
  host.addEventListener("pointermove", move);
  host.addEventListener("pointerup", up);
  host.addEventListener("pointercancel", up);
  host.addEventListener("wheel", wheel, { passive: false });

  const resize = () => {
    const box = host.getBoundingClientRect();
    [width, height] = [Math.max(1, box.width), Math.max(1, box.height)];
    dpr = Math.min(2, window.devicePixelRatio || 1); // sharper than this nobody sees on a map, but the phone would have to draw twice as much
    canvas.width = Math.round(width * dpr);
    canvas.height = Math.round(height * dpr);
    redraw();
  };
  const watch = new ResizeObserver(resize);
  watch.observe(host);
  loadIcons();
  const stops = [
    effect(() => {
      const l = level.value;
      sharp = false;
      if (l) usePicture(l, false);
    }),
    effect(() => {
      siteStates.value, variant.value, core.value, enemyTeam.value, eraIndex.value, prefs.value, isLive.value;
      prepare();
      redraw();
    }),
    effect(() => {
      snapshot.value, selected.value, iconVersion.value, following.value, seenSites.value, coveredBelow.value;
      redraw();
    }),
    effect(() => {
      const request = focusRequest.value;
      if (!request) return;
      following.value = false;
      if (request.zoom) cam.ppm = Math.max(cam.ppm, request.zoom);
      cam.x = request.p[0];
      cam.z = request.p[1] - coveredBelow.peek() / 2 / cam.ppm;
      redraw();
    }),
  ];
  return () => {
    stops.forEach((stop) => stop());
    watch.disconnect();
    cancelAnimationFrame(frame);
    cancelAnimationFrame(gliding);
    host.replaceChildren();
  };
}
