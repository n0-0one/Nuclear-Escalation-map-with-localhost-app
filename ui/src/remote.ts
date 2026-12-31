// The line to the app over HTTP: from a browser tab on the same computer, or
// from another device in the same network. Another device has to show a key: it
// is in the QR code, or handed out for the short code shown in the app.

import { signal } from "@preact/signals";

/** How the line is. "key": this device has not been let in yet. */
export const line = signal<"connecting" | "on" | "lost" | "key">("connecting");
/** This page is open on another device than the app. */
export const guest = signal(false);
export const appVersion = signal("");

const STORE = "ntl.key";
const readKey = () => {
  // It stays in the address on purpose: a home-screen icon or a bookmark made from it keeps working.
  const given = /[#&]k=([A-Za-z0-9]{16,64})/.exec(location.hash)?.[1];
  try {
    if (given) localStorage.setItem(STORE, given);
    return given ?? localStorage.getItem(STORE) ?? "";
  } catch {
    return given ?? "";
  }
};
let key = readKey();
window.addEventListener("hashchange", () => {
  key = readKey();
  hurry();
});

/** An iPad calls itself a Mac; only its touch screen gives it away. */
export const secretIpad = /Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1;
const device = secretIpad ? "ipad" : "";

let current: AbortController | null = null;
/** Ends the wait that is going on, so that the next question goes out at once. */
let hurry = () => {};
async function ask(path: string, init: RequestInit = {}, patience = 8000): Promise<Response> {
  const stop = new AbortController();
  const timer = setTimeout(() => stop.abort(), patience);
  if (init.method !== "POST") current = stop;
  try {
    return await fetch(path, { cache: "no-store", ...init, signal: stop.signal, headers: { ...(key ? { "X-Key": key } : {}) } });
  } finally {
    clearTimeout(timer);
  }
}

export async function command<T>(cmd: string, args: unknown): Promise<T> {
  const response = await ask("/api/cmd", { method: "POST", body: JSON.stringify({ cmd, args }) });
  const body = await response.json();
  if (body.error) throw new Error(body.error);
  return body.ok as T;
}

/** Shows the short code to the app. Resolves to what went wrong, or null. */
export async function pair(code: string): Promise<string | null> {
  try {
    const response = await ask("/api/pair", { method: "POST", body: JSON.stringify({ code }) });
    const body = await response.json();
    if (!body.key) return body.error ?? "That did not work.";
    key = body.key;
    try {
      localStorage.setItem(STORE, key);
    } catch {
      /* it lasts until the page is closed */
    }
    location.replace(`#k=${key}`);
    hurry();
    return null;
  } catch {
    return "The app does not answer. Is this device in the same Wi-Fi as the PC?";
  }
}

/** Keeps asking for news and hands every answer on. A page nobody looks at asks for nothing. */
export function follow(what: "live" | "lite", onNews: (body: any) => void): () => void {
  let stopped = false, wake = () => {}, run = "", version = 0, failures = 0;
  const rest = (ms: number) => new Promise<void>((resolve) => {
    const timer = setTimeout(resolve, ms);
    wake = () => (clearTimeout(timer), resolve());
  });
  hurry = () => {
    current?.abort();
    wake();
  };
  const back = () => !document.hidden && hurry();
  document.addEventListener("visibilitychange", back);
  window.addEventListener("online", hurry);
  (async () => {
    while (!stopped) {
      if (document.hidden) {
        await rest(60_000);
        continue;
      }
      try {
        if (!appVersion.peek()) {
          const hello = await (await ask("/api/hello")).json();
          appVersion.value = hello.version;
          guest.value = hello.guest;
        }
        // the app answers after 20 seconds even when nothing has happened
        const response = await ask(`/api/${what}?run=${run}&since=${version}${device && `&as=${device}`}`, {}, 26_000);
        if (response.status === 401) {
          line.value = "key";
          await rest(4000);
          continue;
        }
        if (!response.ok) throw new Error(String(response.status));
        const body = await response.json();
        if (run && body.run !== run) {
          // the app was started again, perhaps as a newer version that comes with a newer page
          const { version: now } = await (await ask("/api/hello")).json();
          if (now !== appVersion.peek()) return location.reload();
        }
        ({ run, version } = body);
        failures = 0;
        line.value = "on";
        onNews(body);
      } catch {
        // coming back to the page cuts the old question off: that is no failure
        if (++failures > 1 && line.peek() !== "key") line.value = "lost";
        await rest(Math.min(3000, 250 * failures));
      }
    }
  })();
  return () => {
    stopped = true;
    document.removeEventListener("visibilitychange", back);
    window.removeEventListener("online", hurry);
    hurry();
  };
}
