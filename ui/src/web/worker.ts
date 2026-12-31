// The version without a download: the app's engine, compiled for web pages, in a
// worker of its own. The browser lets a page that is covered by the game do
// something only once a minute; a worker keeps going, so nothing is missed.
//
// It reads the page War Thunder serves on the player's own computer, the way
// the app does (crates/engine/src/link.rs), and never talks to anybody else.

interface Engine { memory: WebAssembly.Memory; room(length: number): number; ask(place: number, length: number): number }
export type FromPage =
  | { do: "start"; base: string; game: string; settings: unknown; kept: unknown }
  | { do: "watch"; space: string | null }
  | { do: "command"; id: number; name: string; args: unknown };
export type ToPage =
  | { news: string }
  | { ready: true }
  | { failed: string }
  | { answers: boolean }
  | { keep: string }
  | { id: number; ok?: unknown; error?: string };

const say = (message: ToPage) => postMessage(message);
let engine: Engine | null = null;
let game = "";
/** The browser's word for "this computer", when it wants to hear one. */
let space: string | null = null;
let watching = false;

/** Asks the engine one thing (see crates/web/src/lib.rs). */
function ask(head: string, content: string | Uint8Array = ""): string {
  const { memory, room, ask } = engine!;
  const first = new TextEncoder().encode(`${head}\n`), rest = typeof content === "string" ? new TextEncoder().encode(content) : content;
  const place = room(first.length + rest.length);
  const space = new Uint8Array(memory.buffer, place, first.length + rest.length);
  space.set(first);
  space.set(rest, first.length);
  const at = ask(place, first.length + rest.length);
  const length = new DataView(memory.buffer).getUint32(at, true);
  return new TextDecoder().decode(new Uint8Array(memory.buffer, at + 4, length));
}
const seconds = () => (performance.now() / 1000).toFixed(3);
const unix = () => Math.floor(Date.now() / 1000);

async function start(base: string, settings: unknown, kept: unknown) {
  const load = async (name: string) => {
    const response = await fetch(base + name);
    if (!response.ok) throw new Error(`${name}: ${response.status}`);
    return new Uint8Array(await response.arrayBuffer());
  };
  const [program, core] = await Promise.all([load("engine.wasm"), load("pack/core.json")]);
  engine = (await WebAssembly.instantiate(program, {})).instance.exports as unknown as Engine;
  const levels: { file: string }[] = JSON.parse(new TextDecoder().decode(core)).levels;
  ask("file core.json", core);
  await Promise.all(levels.map(async ({ file }) => {
    const level = await load(`pack/${file}`), roads = JSON.parse(new TextDecoder().decode(level)).roads;
    ask(`file ${file}`, level);
    if (roads) ask(`file levels/${roads}`, await load(`pack/levels/${roads}`));
  }));
  const first = ask("start", JSON.stringify({ settings, kept }));
  if (JSON.parse(first).error) throw new Error(JSON.parse(first).error);
  say({ ready: true });
  say({ news: first });
}

async function get(path: string): Promise<string | null> {
  try {
    const response = await fetch(game + path, { cache: "no-store", signal: AbortSignal.timeout(1500), ...(space && { targetAddressSpace: space }) } as RequestInit);
    return response.ok ? await response.text() : null;
  } catch {
    return null;
  }
}

let demo = false;
let tick = 0, lastLine = 0, quiet = true, answered = false, keptAt = 0;
/** One look at the game: fast-changing pages every time, slow ones in turn. */
async function look(): Promise<number> {
  tick += 1;
  const pages: [string, string][] = [];
  const read = async (name: string, path = name) => {
    const text = await get(path);
    if (text !== null) pages.push([name, text]);
    return text;
  };
  const map = await read("/map_obj.json");
  if (map === null) {
    // not running: a restarted game numbers its messages from 1 again
    lastLine = 0;
    quiet = true;
  } else {
    const empty = map.length < 60;
    if (tick % 4 === 1 || (quiet && !empty)) await read("/map_info.json");
    quiet = empty;
    if (tick % 2 === 0) {
      const lines = await read("/hudmsg", `/hudmsg?lastEvt=0&lastDmg=${lastLine}`);
      for (const [, id] of lines?.matchAll(/"id"\s*:\s*(\d+)/g) ?? []) lastLine = Math.max(lastLine, Number(id));
    }
    const slow = { 3: "/indicators", 5: "/state", 7: "/mission.json" }[tick % 8];
    if (slow) await read(slow);
  }
  if ((map !== null) !== answered) say({ answers: (answered = map !== null) });
  if (demo) return 330;
  say({ news: ask(`pages ${seconds()} ${unix()}`, JSON.stringify(pages)) });
  if (!quiet && Date.now() - keptAt > 10_000) {
    keptAt = Date.now();
    const kept = ask("command keepsake", "null");
    if (kept !== "null") say({ keep: kept });
  }
  return map === null ? 2000 : quiet ? 1000 : 330;
}
async function follow() {
  for (;;) {
    let pause = 330;
    if (demo) say({ news: ask(`tick ${seconds()} ${unix()}`) });
    else if (watching) pause = await look();
    await new Promise((resolve) => setTimeout(resolve, pause));
  }
}

onmessage = async ({ data }: MessageEvent<FromPage>) => {
  if (data.do === "start") {
    game = data.game;
    try {
      await start(data.base, data.settings, data.kept);
      follow();
    } catch (error) {
      say({ failed: String((error as Error).message ?? error) });
    }
  } else if (data.do === "watch") {
    space = data.space;
    watching = true;
  } else {
    const { id, name, args } = data;
    if (!engine) return say({ id, error: "Still loading" });
    const answer = JSON.parse(ask(`command ${name}`, JSON.stringify(args ?? null)));
    if (answer?.error) return say({ id, error: answer.error });
    if (name === "demo_start") demo = true;
    if (name === "demo_stop") {
      [demo, lastLine] = [false, 0];
      // nobody may be watching a game: the page has to hear from here that it is over
      say({ news: ask("command snapshot", "null") });
    }
    say({ id, ok: answer });
  }
};
