// Keeps the screen from switching itself off. Browsers have a function for that,
// but only on https pages; the app's page in the home network is plain http.
// There a tiny silent video does the same: a phone stays awake while one plays.

import { effect, signal } from "@preact/signals";

const STORE = "ntl.awake";
export const awake = signal((() => {
  try {
    return localStorage.getItem(STORE) !== "no";
  } catch {
    return true;
  }
})());
export function setAwake(on: boolean) {
  awake.value = on;
  try {
    localStorage.setItem(STORE, on ? "yes" : "no");
  } catch {
    /* only for this visit then */
  }
}

let video: HTMLVideoElement | null = null;
let lock: { release(): Promise<void> } | null = null;
async function hold() {
  if (document.hidden || !awake.peek()) return;
  if ("wakeLock" in navigator) {
    try {
      lock = await (navigator as any).wakeLock.request("screen");
      return;
    } catch {
      /* refused: the video then */
    }
  }
  if (!video) {
    video = document.createElement("video");
    video.src = "./awake.mp4";
    video.loop = true;
    video.muted = true;
    video.setAttribute("playsinline", "");
    video.className = "awake";
    document.body.append(video);
  }
  video.play().catch(() => {});
}

export function startAwake() {
  // phones only let a page play something after it has been touched
  addEventListener("pointerup", () => (!lock && (!video || video.paused)) && hold());
  document.addEventListener("visibilitychange", () => {
    lock = null; // the system takes it back when the page is left
    hold();
  });
  effect(() => {
    if (awake.value) hold();
    else {
      video?.pause();
      lock?.release().catch(() => {});
      lock = null;
    }
  });
}
