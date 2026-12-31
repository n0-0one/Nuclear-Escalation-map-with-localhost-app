// The bar under an earlier battle: play, stop, and a line to move along. The
// marks on it show when things were destroyed.

import { core } from "../store";
import { closeReview, playing, review, reviewAt, seek, speed } from "../review";
import { clock } from "./format";
import { Icon } from "./shared";

export const when = (unix: number) => new Date(unix * 1000).toLocaleString("en-GB", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });

export function ReviewBar() {
  const r = review.value;
  if (!r) return null;
  const most = Math.max(3, ...r.losses.map(([, n]) => n));
  const drag = (e: PointerEvent) => {
    if (e.type === "pointermove" && !e.buttons) return;
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
    if (e.type === "pointerdown") (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    seek(((e.clientX - box.left) / box.width) * r.length);
  };
  return (
    <div class="review material" role="group" aria-label="Earlier battle">
      <button class="play" aria-label={playing.value ? "Pause" : "Play"} onClick={() => (reviewAt.value >= r.length && seek(0), (playing.value = !playing.value))}>
        <svg viewBox="0 0 20 20" width="18" height="18" fill="currentColor"><path d={playing.value ? "M5 4h3.5v12H5zM11.5 4H15v12h-3.5z" : "M6 3.5v13l11-6.5z"} /></svg>
      </button>
      <span class="num">{clock(reviewAt.value)}</span>
      <div class="line-of-time" onPointerDown={drag} onPointerMove={drag}>
        <svg viewBox={`0 0 ${r.length} 20`} preserveAspectRatio="none">
          {r.losses.map(([t, n]) => <rect key={t} x={t} width={Math.max(2, r.length / 260)} y={20 - 4 - (n / most) * 14} height={4 + (n / most) * 14} />)}
        </svg>
        <i style={{ width: `${(reviewAt.value / r.length) * 100}%` }} />
      </div>
      <span class="num">{clock(r.length)}</span>
      <div class="seg inline">
        {[1, 5, 20].map((n) => <button key={n} class={speed.value === n ? "on" : ""} onClick={() => (speed.value = n)}>{n}×</button>)}
      </div>
      <span class="what">{core.value?.levels.find((l) => l.id === r.battle.level)?.name} · {when(r.battle.unix)}</span>
      <button class="tool plain" aria-label="Back to now" title="Back to now" onClick={closeReview}>{Icon.close}</button>
    </div>
  );
}
