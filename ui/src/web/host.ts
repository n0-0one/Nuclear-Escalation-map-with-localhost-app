// The page's side of the version without a download: starts the engine's worker,
// remembers settings and the battle, and gets the browser's permission to read
// the game's page on this computer.

import { signal } from "@preact/signals";
import type { Snapshot } from "../types";
import type { FromPage, ToPage } from "./worker";

/** How far the page is with the game. */
export const connection = signal<"loading" | "ask" | "asking" | "refused" | "waiting" | "on" | "broken">("loading");
export const broken = signal("");

const SETTINGS = "ntl.web.settings", BATTLE = "ntl.web.battle";
const read = (key: string) => {
  try {
    return JSON.parse(localStorage.getItem(key) ?? "null");
  } catch {
    return null;
  }
};
const write = (key: string, value: string) => {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* full or not allowed: it lasts until the page is closed */
  }
};

/** A simulated game at another address, for testing on a developer's own computer. */
const wished = ["localhost", "127.0.0.1"].includes(location.hostname) ? new URLSearchParams(location.search).get("game") : null;
const game = wished ?? "http://127.0.0.1:8111";

let worker: Worker | null = null;
const tell = (message: FromPage) => worker?.postMessage(message);
const waiting = new Map<number, { resolve(value: unknown): void; reject(error: Error): void }>();
let number = 0;
export function command<T>(name: string, args: unknown): Promise<T> {
  return new Promise((resolve, reject) => {
    waiting.set(++number, { resolve: resolve as (value: unknown) => void, reject });
    tell({ do: "command", id: number, name, args });
  }).then((done) => {
    if (name === "set_settings") write(SETTINGS, JSON.stringify(done));
    if (name === "reset_battle") write(BATTLE, "null");
    return done as T;
  });
}

/** Whether pages may read this computer. Browsers call it by different names, older ones do not ask at all. */
async function permission(): Promise<PermissionState | "unknown"> {
  for (const name of ["loopback-network", "local-network-access"]) {
    try {
      const status = await navigator.permissions.query({ name: name as PermissionName });
      status.onchange = () => status.state === "granted" && watch();
      return status.state;
    } catch {
      /* this browser does not know the name */
    }
  }
  return "unknown";
}

let space: string | null = null;
/** One question to the game from the page itself: only that makes the browser ask the user. */
async function knock(): Promise<boolean> {
  for (const word of ["loopback", "local", null]) {
    try {
      const request = new Request(`${game}/map_info.json`, { cache: "no-store", ...(word && { targetAddressSpace: word }) } as RequestInit);
      space = word;
      await fetch(request, { signal: AbortSignal.timeout(60_000) });
      return true;
    } catch (error) {
      // a word this browser does not know is refused before anything is sent
      if (word && error instanceof TypeError && /targetAddressSpace|enum/i.test(error.message)) continue;
      return false;
    }
  }
  return false;
}
function watch() {
  if (connection.peek() !== "on") connection.value = "waiting";
  tell({ do: "watch", space });
}

/** The user has clicked "Connect". */
export async function connect() {
  connection.value = "asking";
  const answered = await knock();
  const state = await permission();
  if (state === "denied") connection.value = "refused";
  else if (state === "prompt" && !answered) connection.value = "ask"; // closed the question without an answer
  else watch();
}

export function startWeb(onSnapshot: (s: Snapshot) => void): () => void {
  worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
  worker.onerror = (event) => {
    broken.value = event.message || "This browser cannot run the engine.";
    connection.value = "broken";
  };
  worker.onmessage = async ({ data }: MessageEvent<ToPage>) => {
    if ("news" in data) onSnapshot(JSON.parse(data.news));
    else if ("keep" in data) write(BATTLE, data.keep);
    else if ("answers" in data) connection.value = data.answers ? "on" : "waiting";
    else if ("failed" in data) {
      broken.value = data.failed;
      connection.value = "broken";
    } else if ("ready" in data) {
      const state = await permission();
      if (state === "granted") {
        await knock();
        watch();
      } else connection.value = state === "denied" ? "refused" : "ask";
    } else {
      const asked = waiting.get(data.id);
      waiting.delete(data.id);
      if (data.error !== undefined) asked?.reject(new Error(data.error));
      else asked?.resolve(data.ok);
    }
  };
  tell({ do: "start", base: new URL("./", location.href).href, game, settings: read(SETTINGS), kept: read(BATTLE) });
  return () => worker?.terminate();
}
