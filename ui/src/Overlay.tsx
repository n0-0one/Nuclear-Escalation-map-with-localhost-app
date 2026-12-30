// Mini map window: the game's map around the player, north up like the game's
// own, with the nearest air defences, enemy columns and strike alerts.
//
// It stays a map on purpose. Gaijin does not approve of tools that show where
// enemies are relative to the nose of the aircraft on top of the game, so
// nothing turns with the player and nothing out of range is pinned to the rim.

import { useEffect, useRef } from "preact/hooks";
import { effect } from "@preact/signals";
import { graphicsLost } from "./health";
import { crowds, isLive, level, siteName, snapshot, variant } from "./store";
import { loadSmallPicture, pictureSource } from "./map/picture";
import { COLOR, drawChevron, label, rgba } from "./map/symbols";
import { clock, km } from "./ui/format";

const RANGE_M = 40_000;

export function Overlay() {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = canvasRef.current!;
    const ctx = canvas.getContext("2d")!;
    let picture: ImageBitmap | null = null, wanted = "";
    const draw = () => {
      const size = Math.min(canvas.clientWidth, canvas.clientHeight);
      const dpr = Math.min(2, window.devicePixelRatio || 1);
      canvas.width = canvas.clientWidth * dpr;
      canvas.height = canvas.clientHeight * dpr;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, canvas.clientWidth, canvas.clientHeight);
      const cx = canvas.clientWidth / 2, cy = canvas.clientHeight / 2, radius = size / 2 - 6;
      ctx.beginPath();
      ctx.arc(cx, cy, radius, 0, Math.PI * 2);
      ctx.fillStyle = rgba(COLOR.panel, 0.72);
      ctx.fill();
      ctx.strokeStyle = rgba(COLOR.ink, 0.35);
      ctx.lineWidth = 1;
      ctx.stroke();
      for (const fraction of [0.25, 0.5, 0.75]) {
        ctx.beginPath();
        ctx.arc(cx, cy, radius * fraction, 0, Math.PI * 2);
        ctx.strokeStyle = rgba(COLOR.ink, 0.12);
        ctx.stroke();
      }
      const s = snapshot.value, v = variant.value;
      if (!s || !v || !isLive.value || !s.player) {
        label(ctx, s?.link === "offline" ? "Game not running" : "Waiting for a battle", cx, cy - 6, rgba(COLOR.ink, 0.7), 12);
        return;
      }
      const p = s.player;
      const scale = radius / RANGE_M;
      // world -> window, north up
      const place = (w: [number, number]): [number, number, number] => {
        const dx = w[0] - p.p[0], dz = w[1] - p.p[1];
        return [cx + dx * scale, cy - dz * scale, Math.hypot(dx, dz)];
      };
      ctx.save();
      ctx.beginPath();
      ctx.arc(cx, cy, radius, 0, Math.PI * 2);
      ctx.clip();
      const l = level.value;
      if (picture && l && wanted === pictureSource(l)) {
        const [x0, y0] = place([l.bounds[0], l.bounds[3]]), [x1, y1] = place([l.bounds[2], l.bounds[1]]);
        ctx.drawImage(picture, x0, y0, x1 - x0, y1 - y0);
        ctx.fillStyle = rgba(COLOR.panel, 0.3); // a little darker, so the symbols stand out
        ctx.fillRect(cx - radius, cy - radius, radius * 2, radius * 2);
      }
      // weapon reach: one even tint for all of them together, however many overlap
      const reaches = s.cues.map((cue) => ({ cue, at: place(cue.p) })).filter(({ cue, at }) => at[2] < RANGE_M + cue.reach_m);
      ctx.beginPath();
      for (const { cue, at } of reaches) {
        ctx.moveTo(at[0] + cue.reach_m * scale, at[1]);
        ctx.arc(at[0], at[1], cue.reach_m * scale, 0, Math.PI * 2);
      }
      ctx.fillStyle = rgba(COLOR.hostile, 0.13);
      ctx.fill();
      for (const { cue, at } of reaches) {
        ctx.beginPath();
        ctx.arc(at[0], at[1], cue.reach_m * scale, 0, Math.PI * 2);
        ctx.strokeStyle = rgba(COLOR.hostile, cue.inside ? 0.75 : 0.35);
        ctx.stroke();
      }
      for (const alert of [...s.alerts, ...crowds.value.map((c) => ({ ...c, phase: "now" }))]) {
        const [x, y] = place(alert.p);
        ctx.beginPath();
        ctx.arc(x, y, Math.max(7, alert.r * scale), 0, Math.PI * 2);
        ctx.fillStyle = rgba(COLOR.amber, alert.phase === "now" ? 0.45 : 0.2);
        ctx.fill();
        ctx.strokeStyle = COLOR.amber;
        ctx.stroke();
      }
      s.cues.forEach((cue, i) => {
        const [x, y, d] = place(cue.p);
        if (d > RANGE_M) return;
        ctx.beginPath();
        ctx.moveTo(x, y - 5);
        ctx.lineTo(x + 5, y);
        ctx.lineTo(x, y + 5);
        ctx.lineTo(x - 5, y);
        ctx.closePath();
        ctx.fillStyle = COLOR.hostile;
        ctx.fill();
        label(ctx, String(i + 1), x + 7, y - 6, COLOR.ink, 10, "left");
      });
      for (const convoy of s.convoys) {
        if (!convoy.enemy) continue;
        const [x, y, d] = place(convoy.p);
        if (d > RANGE_M) continue;
        drawChevron(ctx, x, y, Math.atan2(convoy.dir[0], convoy.dir[1]), 7, COLOR.amber, convoy.state === "observed" ? "solid" : "hollow");
      }
      // the player's own marks: point of interest and numbered aiming points
      let aimNumber = 0;
      for (const mark of s.contacts) {
        if (mark.kind !== "aim" && mark.kind !== "poi") continue;
        if (mark.kind === "aim") aimNumber += 1;
        const [x, y, d] = place(mark.p), tint = mark.kind === "aim" ? COLOR.aim : COLOR.poi;
        if (d > RANGE_M) continue;
        ctx.beginPath();
        ctx.arc(x, y, 6.5, 0, Math.PI * 2);
        ctx.strokeStyle = tint;
        ctx.lineWidth = 2;
        ctx.stroke();
        ctx.lineWidth = 1;
        if (mark.kind === "aim") label(ctx, String(aimNumber), x - 8, y - 15, tint, 10.5, "right");
      }
      ctx.restore();
      // the player, pointing where the aircraft flies
      ctx.save();
      ctx.translate(cx, cy);
      ctx.rotate(Math.atan2(p.dir[0], p.dir[1]));
      ctx.beginPath();
      ctx.moveTo(0, -9);
      ctx.lineTo(6.5, 6.5);
      ctx.lineTo(0, 3);
      ctx.lineTo(-6.5, 6.5);
      ctx.closePath();
      ctx.fillStyle = "#ffd60a";
      ctx.fill();
      ctx.lineWidth = 1;
      ctx.strokeStyle = rgba(COLOR.panel, 0.9);
      ctx.stroke();
      ctx.restore();
      label(ctx, "N", cx, cy - radius + 4, rgba(COLOR.ink, 0.8), 11);
      label(ctx, `${RANGE_M / 1000} km`, cx, cy + radius - 17, rgba(COLOR.ink, 0.6), 10.5);
    };
    let losses = 0;
    const stopPicture = effect(() => {
      const l = level.value, src = l ? pictureSource(l) : "";
      if (src === wanted && graphicsLost.value === losses) return;
      losses = graphicsLost.value;
      wanted = src;
      picture = null;
      if (!l || !src) return;
      loadSmallPicture(l, 1024)
        .then((loaded) => {
          if (wanted !== src) return;
          picture = loaded;
          draw();
        })
        .catch(() => {}); // the mini map works without its background
    });
    const stop = snapshot.subscribe(draw);
    const observer = new ResizeObserver(draw);
    observer.observe(canvas);
    return () => {
      stop();
      stopPicture();
      observer.disconnect();
    };
  }, []);

  const s = snapshot.value, v = variant.value;
  const alert = s?.alerts[0];
  const threat = s?.cues.find((cue) => cue.inside);
  const crowd = crowds.value[0];
  return (
    <div class="overlay" data-tauri-drag-region>
      <canvas ref={canvasRef} data-tauri-drag-region />
      <div class="overlay-lines" data-tauri-drag-region>
        {threat && v && <div class="line hostile">In range · {siteName(v.sites[threat.site])} · {km(threat.dist_m)}</div>}
        {alert && v && (
          <div class="line amber">
            {alert.phase === "now" ? "Now" : `In ${clock(alert.eta_s)}`} · {alert.count} units · {siteName(v.sites[alert.site])}
          </div>
        )}
        {!alert && crowd && v && (
          <div class="line amber">
            {crowd.count} vehicles in one place · {crowd.site !== null ? siteName(v.sites[crowd.site]) : "on the road"}
          </div>
        )}
      </div>
    </div>
  );
}
