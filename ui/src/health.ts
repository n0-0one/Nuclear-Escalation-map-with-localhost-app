// Keeps the window alive. Three things can leave it black, white or broken:
//
// * The graphics card loses what it held: its driver restarted, the game took the
//   screen over, the computer woke up. Everything prepared as a picture is empty
//   then and has to be made again, or the map stays black.
// * A mistake in one part of the interface: that part is drawn afresh (ui/Safe.tsx).
// * The page itself is gone or stands still. It cannot help itself then, so it
//   gives the desktop side a sign of life every two seconds; when the signs stop
//   coming, that side starts the window again (desktop/src/window.rs).

import { signal } from "@preact/signals";
import { isDesktop, shell } from "./transport";

/** The latest problems, for "Copy diagnostics". */
const problems: string[] = [];
export const recentProblems = () => [...problems];
export function reportProblem(what: string) {
  const text = what.replace(/\s+/g, " ").slice(0, 400);
  if (problems[problems.length - 1]?.endsWith(text)) return;
  problems.push(`${new Date().toISOString().slice(0, 19)} ${text}`);
  if (problems.length > 30) problems.shift();
  console.warn(text);
  if (isDesktop) shell("report_problem", { what: text }).catch(() => {});
}

/** Goes up whenever prepared pictures were lost. Whoever keeps some makes them again. */
export const graphicsLost = signal(0);

/** A canvas like the map's, with known content: when it is empty, so is everything else. */
let probe: CanvasRenderingContext2D | null = null;
let eye: CanvasRenderingContext2D | null = null;
let rebuildTimer = 0;
/** When everything was drawn again. */
const rebuilds: number[] = [];
const rebuiltWithin = (ms: number) => rebuilds.filter((at) => Date.now() - at < ms).length;
/** The game leaves too little of the graphics card's memory: make do with smaller pictures. */
export const shortOfMemory = () => rebuiltWithin(15 * 60_000) >= 3;

const fillProbe = () => {
  if (!probe) return;
  probe.fillStyle = "#0a84ff";
  probe.fillRect(0, 0, 300, 300);
};
function rebuild(why: string) {
  if (rebuildTimer) return;
  // every canvas reports the loss on its own: answer once, when all of them are back
  rebuildTimer = window.setTimeout(() => {
    rebuildTimer = 0;
    if (!rebuiltWithin(1500)) rebuilds.push(Date.now()); // one loss is sometimes noticed twice
    reportProblem(`The graphics were lost (${why}); drawing everything again.`);
    fillProbe();
    graphicsLost.value = graphicsLost.peek() + 1;
  }, rebuiltWithin(60_000) < 3 ? 150 : 2000);
}
/** The desktop side has seen it too: that only matters when this side has not. */
const graphicsGone = () => rebuiltWithin(5000) || rebuild("the graphics process was restarted");

function look() {
  if (!probe || !eye || document.visibilityState !== "visible" || rebuildTimer) return;
  eye.clearRect(0, 0, 1, 1);
  eye.drawImage(probe.canvas, 150, 150, 1, 1, 0, 0, 1, 1);
  if (eye.getImageData(0, 0, 1, 1).data[3] === 0) rebuild("found empty");
}

function canvas(size: number, options?: CanvasRenderingContext2DSettings) {
  const element = document.createElement("canvas");
  element.width = element.height = size;
  return element.getContext("2d", options);
}

/** When the page last got something onto the screen. */
let painted = Date.now();

export function startHealth() {
  window.addEventListener("error", (event) => reportProblem(`Error: ${event.error?.stack ?? event.message}`));
  window.addEventListener("unhandledrejection", (event) => reportProblem(`Error: ${event.reason?.stack ?? event.reason}`));

  probe = canvas(300);
  eye = canvas(1, { willReadFrequently: true });
  fillProbe();
  probe?.canvas.addEventListener("contextrestored", () => rebuild("reported by the browser"));
  setInterval(look, 3000);
  document.addEventListener("visibilitychange", look);
  window.addEventListener("focus", look);

  if (!isDesktop) return;
  (window as any).__TAURI__?.event?.listen("graphics-lost", graphicsGone);
  const sign = () => {
    requestAnimationFrame(() => (painted = Date.now()));
    // In front of the user but nothing gets painted: that is a white or frozen window.
    const stuck = document.hasFocus() && document.visibilityState === "visible" && Date.now() - painted > 8000;
    if (!stuck) shell("alive").catch(() => {});
  };
  sign();
  setInterval(sign, 2000);
  document.addEventListener("visibilitychange", () => (painted = Date.now()));
  window.addEventListener("focus", () => (painted = Date.now()));
}
