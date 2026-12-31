// Keeps the screen from switching itself off. Browsers have a function for that,
// but only on https pages; the app's page in the home network is plain http.
// There a tiny silent video does the same: a phone stays awake while one plays.
// iPhones only count one that has a sound track and does not simply repeat, so
// this one jumps back by itself shortly before its end.

import { effect, signal } from "@preact/signals";
import clip from "./awake-clip";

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
    // music that is playing on the phone goes on
    const session = (navigator as any).audioSession;
    if (session) session.type = "ambient";
    const element = (video = document.createElement("video"));
    element.src = clip;
    element.setAttribute("playsinline", "");
    element.setAttribute("title", "Keeps the screen on");
    element.className = "awake";
    element.addEventListener("timeupdate", () => element.currentTime > 2.5 && (element.currentTime = 0.1));
    document.body.append(element);
  }
  video.play().catch(() => {});
}

export function startAwake() {
  // phones only let a page play something after it has been touched, and they
  // do not agree on which of these is the touch that counts
  for (const touch of ["pointerup", "touchend", "click"]) addEventListener(touch, () => !lock && (!video || video.paused) && hold(), { passive: true });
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
