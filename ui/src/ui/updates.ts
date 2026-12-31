// New versions of the app itself. The desktop side asks GitHub once a minute
// and tells this window (desktop/src/appupdate.rs), so a release reaches every
// open copy within about a minute. Nothing is installed without a click; after
// one, it is downloaded, checked against its published SHA-256, installed
// without questions, and the app starts again by itself.

import { computed, effect, signal, untracked } from "@preact/signals";
import { isLive, liveSnapshot } from "../store";
import { isDesktop, shell } from "../transport";

export interface AppUpdate {
  current: string;
  latest: string;
  newer: boolean;
  /** Running from the portable ZIP: the new ZIP is unpacked over this folder. */
  portable: boolean;
  /** The user already let it install, but this is still the old version. */
  stuck: boolean;
}

/** What is known about the newest version. */
export const appUpdate = signal<AppUpdate | null>(null);
/** The installation that is running: how much is downloaded, then the restart. */
export const updating = signal<{ percent: number; restarting?: boolean } | null>(null);
export const updateError = signal<string | null>(null);
/** The answer to "Check now" in Settings. */
export const updateMessage = signal("");
/** The version that was put off until the next start. */
const later = signal("");
export const putOffUpdate = () => {
  later.value = appUpdate.value?.latest ?? "";
  updateError.value = null;
};

/** A real battle is going on: nothing that can wait gets in the way now. */
export const fighting = computed(() => liveSnapshot.value?.link === "battle" && !liveSnapshot.value.demo);
/** In a battle only the small button at the top shows; the banner waits until it is over. */
export const bannerShown = computed(() => {
  const update = appUpdate.value;
  if (!update?.newer) return false;
  if (updating.value || updateError.value) return true;
  return !fighting.value && later.value !== update.latest;
});

function receive(info: AppUpdate | null) {
  if (!info || updating.peek()) return;
  const known = appUpdate.peek();
  if (known?.latest === info.latest && known.stuck === info.stuck) return;
  if (known && known.latest !== info.latest) updateError.value = null;
  appUpdate.value = info;
}

export async function checkForUpdate(manual = false) {
  if (!isDesktop) {
    if (manual) updateMessage.value = "Updates are handled by the desktop app.";
    return;
  }
  if (manual) updateMessage.value = "Checking…";
  try {
    const info = await shell<AppUpdate>("app_update_check");
    receive(info);
    if (manual && info) updateMessage.value = info.newer ? "" : `You have the latest version (${info.current}).`;
  } catch (error) {
    if (manual) updateMessage.value = String((error as Error).message ?? error);
  }
}

export async function installUpdate() {
  if (!appUpdate.value?.newer || updating.value) return;
  updateError.value = null;
  updateMessage.value = "";
  updating.value = { percent: 0 };
  const failed = (message: string) => {
    updating.value = null;
    updateError.value = message;
  };
  try {
    await shell("app_update_install");
    updating.value = { percent: 100, restarting: true };
    // The app closes within a second and the new version starts by itself.
    setTimeout(() => failed("The app did not restart by itself. Close it and start it again."), 45_000);
  } catch (error) {
    failed(String((error as Error).message ?? error));
  }
}

let lastCheck = 0;
/** Asks without bothering anyone, at most once a minute. */
export function quietCheck() {
  if (updating.peek() || Date.now() - lastCheck < 60_000) return;
  lastCheck = Date.now();
  checkForUpdate();
}

let started = false;
/** Besides the desktop side's own rhythm: right after the start, when the window comes to the front, and after a battle. */
export function startUpdateChecks() {
  if (!isDesktop || started) return;
  started = true;
  const events = (window as any).__TAURI__?.event;
  events?.listen("app-update", (event: { payload: AppUpdate }) => receive(event.payload));
  events?.listen("app-update-progress", (event: { payload: number }) => {
    if (updating.peek() && !updating.peek()!.restarting) updating.value = { percent: event.payload };
  });
  setTimeout(quietCheck, 1500);
  window.addEventListener("focus", quietCheck);
  document.addEventListener("visibilitychange", () => document.visibilityState === "visible" && quietCheck());
  let before = false;
  effect(() => {
    const now = isLive.value;
    if (before && !now) untracked(quietCheck);
    before = now;
  });
}
