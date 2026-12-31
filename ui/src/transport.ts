// Talks to the engine. Inside the desktop app this goes through Tauri; in a
// browser tab it goes through the page the app serves (remote.ts); and the
// version without a download has the engine in the page itself (web/).

import * as remote from "./remote";
import * as web from "./web/host";
import type { Snapshot } from "./types";

const tauri = (window as any).__TAURI_INTERNALS__ as { invoke: (cmd: string, args?: unknown) => Promise<any> } | undefined;
export const isDesktop = !!tauri;
declare const __WEB__: boolean;
/** The version without a download, on a website. */
export const isWeb = __WEB__;
/** Some things are only said to people on Windows. */
export const onWindows = navigator.userAgent.includes("Windows");

const packBase = (() => {
  if (isWeb) return "./pack/";
  if (!tauri) return "/pack/";
  // Custom protocols look different on Windows (WebView2) and elsewhere.
  return onWindows ? "http://pack.localhost/" : "pack://localhost/";
})();

export const packUrl = (path: string) => packBase + path;

/** A phone's Wi-Fi drops out now and then: what got lost on the way is asked for again. */
export async function packJson<T>(path: string): Promise<T> {
  for (let pause = 400; ; pause *= 2) {
    let status: number;
    try {
      const response = await fetch(packUrl(path));
      if (response.ok) return await response.json();
      status = response.status;
    } catch (error) {
      if (pause > 10_000) throw error;
      await new Promise((resolve) => setTimeout(resolve, pause));
      continue;
    }
    throw new Error(`${path}: ${status}`);
  }
}

export async function command<T = unknown>(cmd: string, args: unknown = {}): Promise<T> {
  if (tauri) return tauri.invoke("engine", { cmd, args });
  return isWeb ? web.command<T>(cmd, args) : remote.command<T>(cmd, args);
}

/** Desktop-only actions (window handling, updates). Resolves to null in a browser. */
export async function shell<T = unknown>(cmd: string, args: Record<string, unknown> = {}): Promise<T | null> {
  if (!tauri) return null;
  return tauri.invoke(cmd, args);
}

export function subscribe(onSnapshot: (snapshot: Snapshot) => void): () => void {
  if (tauri) {
    let stopped = false;
    // Lazy import keeps the Tauri event plumbing out of the browser build path.
    let unlisten: (() => void) | undefined;
    const events = (window as any).__TAURI__?.event;
    events?.listen("snapshot", (event: { payload: string }) => {
      if (!stopped) onSnapshot(JSON.parse(event.payload));
    }).then((stop: () => void) => (unlisten = stop));
    command<Snapshot>("snapshot").then((s) => !stopped && onSnapshot(s)).catch(() => {});
    return () => {
      stopped = true;
      unlisten?.();
    };
  }
  return isWeb ? web.startWeb(onSnapshot) : remote.follow("live", (body) => onSnapshot(body.snapshot));
}
